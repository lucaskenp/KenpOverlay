//! Verified self-update: download, check the signature and the hash, extract, swap the files.
//!
//! Governing: ADR-0008 (minisign signature over `SHA256SUMS`, the running exe is renamed to
//! `.old`), SPEC-0006 REQ "Atualização verificada".

use std::fmt;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::github::Release;
use crate::http::{Client, NetError};

/// minisign public key of the releases (the secret key is only in the repository secrets).
pub const PUBLIC_KEY: &str = include_str!("update.pub");

const ZIP_LIMIT: u64 = 64 * 1024 * 1024;
const SMALL_LIMIT: u64 = 64 * 1024;
/// Folder inside the install dir where the new version is extracted before the swap.
const STAGING: &str = ".update";
/// A file that only an installed copy has next to the exe (absent in `target/`).
const INSTALL_MARKER: &str = "data/areas.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    Net(NetError),
    /// Running from a build folder, not from an extracted release.
    NotInstalled,
    BadSignature,
    HashMismatch,
    BadArchive(String),
    Io(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Net(e) => write!(f, "Falha no download: {e}"),
            Self::NotInstalled => {
                f.write_str("Atualização só funciona na versão instalada (ZIP da release).")
            }
            Self::BadSignature | Self::HashMismatch => {
                f.write_str("Download inválido: atualização cancelada.")
            }
            Self::BadArchive(e) => write!(f, "Arquivo da release inválido ({e})."),
            Self::Io(e) => write!(f, "Não foi possível gravar os arquivos ({e})."),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<NetError> for UpdateError {
    fn from(e: NetError) -> Self {
        Self::Net(e)
    }
}

fn io(e: &std::io::Error) -> UpdateError {
    UpdateError::Io(e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Downloading,
    Verifying,
    Installing,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            use fmt::Write;
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// One line of `SHA256SUMS` (the `sha256sum` format).
pub fn sums_line(hash: &str, name: &str) -> String {
    format!("{hash}  {name}\n")
}

fn hash_for<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim_start().trim_start_matches('*') == name).then_some(hash)
    })
}

/// Checks the signature of `sums` with `public_key`, then the hash of `zip` listed in it.
///
/// # Errors
/// [`UpdateError::BadSignature`] or [`UpdateError::HashMismatch`].
pub fn verify(
    public_key: &str,
    sums: &[u8],
    signature: &[u8],
    zip_name: &str,
    zip: &[u8],
) -> Result<(), UpdateError> {
    let pk = minisign_verify::PublicKey::decode(public_key.trim())
        .map_err(|_| UpdateError::BadSignature)?;
    let sig = std::str::from_utf8(signature)
        .ok()
        .and_then(|s| minisign_verify::Signature::decode(s.trim()).ok())
        .ok_or(UpdateError::BadSignature)?;
    pk.verify(sums, &sig, false)
        .map_err(|_| UpdateError::BadSignature)?;
    let sums = std::str::from_utf8(sums).map_err(|_| UpdateError::HashMismatch)?;
    match hash_for(sums, zip_name) {
        Some(h) if h.eq_ignore_ascii_case(&sha256_hex(zip)) => Ok(()),
        _ => Err(UpdateError::HashMismatch),
    }
}

/// Relative path of a ZIP entry, refusing absolute paths and `..`.
fn safe_relative(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    let ok = path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (ok && !name.is_empty()).then(|| path.to_path_buf())
}

/// Extracts `zip` into `dest`.
///
/// # Errors
/// Unreadable archive, an entry outside `dest`, or a write failure.
pub fn extract(zip: &[u8], dest: &Path) -> Result<(), UpdateError> {
    let bad = |e: &dyn fmt::Display| UpdateError::BadArchive(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| bad(&e))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| bad(&e))?;
        let name = entry.name().map_err(|e| bad(&e))?.replace('\\', "/");
        let rel = safe_relative(&name)
            .ok_or_else(|| UpdateError::BadArchive(format!("caminho {name}")))?;
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| io(&e))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| io(&e))?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| bad(&e))?;
        fs::write(&out, bytes).map_err(|e| io(&e))?;
    }
    Ok(())
}

/// Where the running exe goes during the swap.
pub fn old_exe(exe: &Path) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    exe.with_file_name(name)
}

/// Moves everything from `staging` into `install_dir`. `data/` and `guide/` (folders) are
/// replaced whole, so files removed in the new version do not linger. The exe named `exe_name`
/// is renamed to `.old` first, because Windows does not let a running exe be overwritten.
///
/// # Errors
/// A file that cannot be moved (the install may then be partial; the `.old` exe still runs).
pub fn install(staging: &Path, install_dir: &Path, exe_name: &str) -> Result<(), UpdateError> {
    let mut entries: Vec<_> = fs::read_dir(staging)
        .map_err(|e| io(&e))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    // The exe first: if it cannot move, nothing else has changed yet.
    entries.sort_by_key(|p| p.file_name().is_none_or(|n| n != exe_name));
    for staged in entries {
        let Some(name) = staged.file_name() else {
            continue;
        };
        let target = install_dir.join(name);
        if staged.is_dir() {
            if target.exists() {
                fs::remove_dir_all(&target).map_err(|e| io(&e))?;
            }
        } else if name == exe_name && target.exists() {
            let old = old_exe(&target);
            if old.exists() {
                fs::remove_file(&old).map_err(|e| io(&e))?;
            }
            fs::rename(&target, &old).map_err(|e| io(&e))?;
        }
        fs::rename(&staged, &target).map_err(|e| io(&e))?;
    }
    fs::remove_dir_all(staging).map_err(|e| io(&e))
}

/// Deletes the `.old` exe left by an update. It can only be deleted once the old process has
/// exited, so this also waits (up to `wait`) for the previous instance to release the hotkeys.
pub fn cleanup_old(exe: &Path, wait: Duration) {
    let old = old_exe(exe);
    let until = Instant::now() + wait;
    while old.exists() && fs::remove_file(&old).is_err() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Downloads, verifies and installs `release` next to `exe`. The caller restarts the app.
///
/// # Errors
/// See [`UpdateError`]. Nothing is written before the signature and the hash check.
pub fn run(
    client: &Client,
    release: &Release,
    exe: &Path,
    mut progress: impl FnMut(Stage),
) -> Result<(), UpdateError> {
    let install_dir = exe.parent().ok_or(UpdateError::NotInstalled)?;
    if !install_dir.join(INSTALL_MARKER).is_file() {
        return Err(UpdateError::NotInstalled);
    }
    let exe_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(UpdateError::NotInstalled)?;

    progress(Stage::Downloading);
    let zip = client.get(&release.zip.url, "application/octet-stream", ZIP_LIMIT)?;
    let sums = client.get(&release.sums.url, "application/octet-stream", SMALL_LIMIT)?;
    let sig = client.get(&release.sig.url, "application/octet-stream", SMALL_LIMIT)?;

    progress(Stage::Verifying);
    verify(PUBLIC_KEY, &sums, &sig, &release.zip.name, &zip)?;

    progress(Stage::Installing);
    let staging = install_dir.join(STAGING);
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| io(&e))?;
    }
    extract(&zip, &staging)?;
    for needed in [exe_name, INSTALL_MARKER] {
        if !staging.join(needed).is_file() {
            let _ = fs::remove_dir_all(&staging);
            return Err(UpdateError::BadArchive(format!("falta {needed}")));
        }
    }
    install(&staging, install_dir, exe_name)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    struct Keys {
        public: String,
        secret: minisign::SecretKey,
    }

    fn keys() -> Keys {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        Keys {
            public: kp.pk.to_box().unwrap().into_string(),
            secret: kp.sk,
        }
    }

    fn sign(k: &Keys, data: &[u8]) -> Vec<u8> {
        minisign::sign(None, &k.secret, Cursor::new(data), None, None)
            .unwrap()
            .into_string()
            .into_bytes()
    }

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibe-net-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn embedded_public_key_is_valid() {
        minisign_verify::PublicKey::decode(PUBLIC_KEY.trim()).unwrap();
    }

    #[test]
    fn verifies_signed_sums_and_hash() {
        let k = keys();
        let zip = b"zip bytes".to_vec();
        let sums = sums_line(&sha256_hex(&zip), "a.zip");
        let sig = sign(&k, sums.as_bytes());
        verify(&k.public, sums.as_bytes(), &sig, "a.zip", &zip).unwrap();
    }

    #[test]
    fn rejects_tampered_zip_sums_or_other_key() {
        let k = keys();
        let zip = b"zip bytes".to_vec();
        let sums = sums_line(&sha256_hex(&zip), "a.zip");
        let sig = sign(&k, sums.as_bytes());

        let tampered_zip = verify(&k.public, sums.as_bytes(), &sig, "a.zip", b"evil");
        assert_eq!(tampered_zip, Err(UpdateError::HashMismatch));

        let evil_sums = sums_line(&sha256_hex(b"evil"), "a.zip");
        let tampered_sums = verify(&k.public, evil_sums.as_bytes(), &sig, "a.zip", b"evil");
        assert_eq!(tampered_sums, Err(UpdateError::BadSignature));

        let other = keys();
        let other_sig = sign(&other, evil_sums.as_bytes());
        let wrong_key = verify(
            &k.public,
            evil_sums.as_bytes(),
            &other_sig,
            "a.zip",
            b"evil",
        );
        assert_eq!(wrong_key, Err(UpdateError::BadSignature));

        let missing = verify(&k.public, sums.as_bytes(), &sig, "b.zip", &zip);
        assert_eq!(missing, Err(UpdateError::HashMismatch));
        assert_eq!(
            verify(&k.public, sums.as_bytes(), b"garbage", "a.zip", &zip),
            Err(UpdateError::BadSignature)
        );
    }

    #[test]
    fn refuses_entries_outside_the_folder() {
        for bad in ["../evil.exe", "/abs.txt", "data/../../x", "C:/x"] {
            assert_eq!(safe_relative(bad), None, "{bad}");
        }
        assert!(safe_relative("data/areas.json").is_some());
        let dir = temp_dir("extract-bad");
        let zip = make_zip(&[("ok.txt", b"1"), ("../evil.txt", b"2")]);
        assert!(matches!(
            extract(&zip, &dir),
            Err(UpdateError::BadArchive(_))
        ));
        assert!(!dir.parent().unwrap().join("evil.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_and_keeps_the_old_exe() {
        let root = temp_dir("install");
        let install_dir = root.join("app");
        fs::create_dir_all(install_dir.join("guide")).unwrap();
        fs::write(install_dir.join("app.exe"), "old exe").unwrap();
        fs::write(
            install_dir.join("guide/act-9.json"),
            "removed in new version",
        )
        .unwrap();
        fs::write(install_dir.join("NOTICE.md"), "old notice").unwrap();

        let staging = root.join("staging");
        let zip = make_zip(&[
            ("app.exe", b"new exe"),
            ("guide/act-1.json", b"{}"),
            ("NOTICE.md", b"new notice"),
        ]);
        extract(&zip, &staging).unwrap();
        install(&staging, &install_dir, "app.exe").unwrap();

        let read = |p: &str| fs::read_to_string(install_dir.join(p)).unwrap();
        assert_eq!(read("app.exe"), "new exe");
        assert_eq!(read("app.exe.old"), "old exe");
        assert_eq!(read("NOTICE.md"), "new notice");
        assert_eq!(read("guide/act-1.json"), "{}");
        assert!(!install_dir.join("guide/act-9.json").exists());
        assert!(!staging.exists());

        cleanup_old(&install_dir.join("app.exe"), Duration::ZERO);
        assert!(!install_dir.join("app.exe.old").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_to_update_outside_an_install() {
        let dir = temp_dir("not-installed");
        let release = crate::github::parse_release(
            br#"{"tag_name":"v9.0.0","html_url":"h","assets":[
                {"name":"KenpOverlay-v9.0.0-windows-x64.zip","browser_download_url":"https://github.com/z","size":1},
                {"name":"SHA256SUMS","browser_download_url":"https://github.com/s","size":1},
                {"name":"SHA256SUMS.minisig","browser_download_url":"https://github.com/m","size":1}]}"#,
        )
        .unwrap();
        let result = run(&Client::new(), &release, &dir.join("app.exe"), |_| {});
        assert_eq!(result, Err(UpdateError::NotInstalled));
        let _ = fs::remove_dir_all(&dir);
    }
}
