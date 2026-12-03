//! Release tasks: signing key, tag check and the portable ZIP.
//!
//! Governing: ADR-0008 (signed releases), ADR-0006 (the same commands run locally and in CI),
//! SPEC-0006 REQ "Release assinada".

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use vibe_net::Version;
use vibe_net::github::{SIG_NAME, SUMS_NAME, zip_name};
use vibe_net::update::{PUBLIC_KEY, sha256_hex, sums_line, verify};

const EXE: &str = "kenp-overlay.exe";
const PUBLIC_KEY_FILE: &str = "crates/net/src/update.pub";
const SECRET_ENV: &str = "MINISIGN_SECRET_KEY";

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1);
}

/// Creates the release signing key pair: the public key goes into the app, the secret key to
/// `path` (default `%USERPROFILE%\.kenpoverlay\minisign.key`, outside the repository).
pub fn keygen(path: Option<PathBuf>) {
    let path = path.unwrap_or_else(|| {
        let home = std::env::var_os("USERPROFILE").unwrap_or_else(|| fail("USERPROFILE not set"));
        Path::new(&home).join(".kenpoverlay").join("minisign.key")
    });
    if path.exists() {
        fail(&format!(
            "{} already exists; delete it first to make a new key (old releases stay valid only with the old key)",
            path.display()
        ));
    }
    let kp =
        minisign::KeyPair::generate_unencrypted_keypair().unwrap_or_else(|e| fail(&e.to_string()));
    let secret = kp
        .sk
        .to_box(Some("KenpOverlay release key"))
        .unwrap_or_else(|e| fail(&e.to_string()))
        .into_string();
    let public = kp
        .pk
        .to_box()
        .unwrap_or_else(|e| fail(&e.to_string()))
        .into_string();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap_or_else(|e| fail(&e.to_string()));
    }
    fs::write(&path, secret).unwrap_or_else(|e| fail(&e.to_string()));
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("root");
    fs::write(root.join(PUBLIC_KEY_FILE), public).unwrap_or_else(|e| fail(&e.to_string()));
    println!(
        "secret key: {} (keep a backup; never commit it)",
        path.display()
    );
    println!("public key: {PUBLIC_KEY_FILE} (commit it)");
    println!("then: gh secret set {SECRET_ENV} < \"{}\"", path.display());
}

/// Fails unless `tag` is `v` + the workspace version.
pub fn check_tag(tag: &str) {
    let current = Version::current();
    if Version::parse(tag) != Some(current) || !tag.starts_with('v') {
        fail(&format!(
            "tag {tag} does not match the Cargo.toml version {current} (expected {})",
            current.tag()
        ));
    }
    println!("tag {tag} matches version {current}");
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| fail(&format!("{}: {e}", dir.display())))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn build_zip(root: &Path, exe: &Path) -> Vec<u8> {
    let mut files = vec![
        (EXE.to_owned(), exe.to_path_buf()),
        ("LICENSE".to_owned(), root.join("LICENSE")),
        ("NOTICE.md".to_owned(), root.join("NOTICE.md")),
    ];
    for dir in ["data", "guide"] {
        let mut found = Vec::new();
        files_under(&root.join(dir), &mut found);
        for p in found {
            let rel = p.strip_prefix(root).expect("under root");
            let name = rel.to_string_lossy().replace('\\', "/");
            files.push((name, p));
        }
    }
    // Fixed timestamps: the same inputs give the same ZIP (ADR-0006).
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, path) in &files {
        let bytes = fs::read(path).unwrap_or_else(|e| fail(&format!("{}: {e}", path.display())));
        w.start_file(name.as_str(), options)
            .unwrap_or_else(|e| fail(&e.to_string()));
        w.write_all(&bytes).unwrap_or_else(|e| fail(&e.to_string()));
    }
    println!("{} files in the ZIP", files.len());
    w.finish()
        .unwrap_or_else(|e| fail(&e.to_string()))
        .into_inner()
}

fn sign(data: &[u8], version: Version) -> Vec<u8> {
    // An unset repository secret reaches the workflow as an empty string.
    let secret = std::env::var(SECRET_ENV)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            fail(&format!(
                "{SECRET_ENV} is not set: no release without a signature"
            ))
        });
    let sk = minisign::SecretKeyBox::from_string(secret.trim())
        .and_then(minisign::SecretKeyBox::into_unencrypted_secret_key)
        .unwrap_or_else(|e| fail(&format!("{SECRET_ENV}: {e}")));
    let trusted = format!("KenpOverlay {}", version.tag());
    minisign::sign(None, &sk, Cursor::new(data), Some(&trusted), None)
        .unwrap_or_else(|e| fail(&e.to_string()))
        .into_string()
        .into_bytes()
}

/// Builds `dist/` from `target/release/kenp-overlay.exe`: the ZIP, `SHA256SUMS` and, with
/// `--sign`, `SHA256SUMS.minisig`, checked against the public key built into the app.
pub fn dist(root: &Path, signed: bool) {
    let exe = root.join("target/release").join(EXE);
    if !exe.is_file() {
        fail(&format!(
            "{} not found: run `cargo build --release --locked -p kenp-overlay` first",
            exe.display()
        ));
    }
    let version = Version::current();
    let out = root.join("dist");
    if out.exists() {
        fs::remove_dir_all(&out).unwrap_or_else(|e| fail(&e.to_string()));
    }
    fs::create_dir_all(&out).unwrap_or_else(|e| fail(&e.to_string()));

    let name = zip_name(version);
    let zip = build_zip(root, &exe);
    let sums = sums_line(&sha256_hex(&zip), &name);
    fs::write(out.join(&name), &zip).unwrap_or_else(|e| fail(&e.to_string()));
    fs::write(out.join(SUMS_NAME), &sums).unwrap_or_else(|e| fail(&e.to_string()));
    print!("{sums}");

    if signed {
        let sig = sign(sums.as_bytes(), version);
        verify(PUBLIC_KEY, sums.as_bytes(), &sig, &name, &zip).unwrap_or_else(|e| {
            fail(&format!(
                "the signature does not match the public key in {PUBLIC_KEY_FILE}: {e}"
            ))
        });
        fs::write(out.join(SIG_NAME), sig).unwrap_or_else(|e| fail(&e.to_string()));
        println!("signed and verified with the app's public key");
    }
    println!("dist/ ready for {}", version.tag());
}
