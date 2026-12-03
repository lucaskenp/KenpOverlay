//! Build Planner files: finds `.build` files (alone or inside a ZIP) the player downloaded,
//! and installs them in the game's `BuildPlanner` folder with a backup of what they replace.
//! No network: the player downloads the file in the browser.
//!
//! Governing: ADR-0009 (import the downloaded file, never delete, untrusted input),
//! ADR-0002 (only files in a folder the game reads), SPEC-0007.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Largest `.build` accepted.
pub const MAX_BUILD_BYTES: u64 = 1024 * 1024;
/// Largest `.zip` opened.
pub const MAX_ZIP_BYTES: u64 = 16 * 1024 * 1024;
/// Most entries read from one ZIP.
pub const MAX_ZIP_ENTRIES: usize = 64;
/// How far back the Downloads search goes.
pub const SCAN_WINDOW: Duration = Duration::from_hours(14 * 24);
/// Sub-folder of `BuildPlanner` that keeps replaced and removed builds.
pub const BACKUP_DIR: &str = "backup";

/// `Documents\My Games\Path of Exile 2`: created by the game on its first run.
pub fn game_dir(documents: &Path) -> PathBuf {
    documents.join("My Games").join("Path of Exile 2")
}

/// The folder the game reads `.build` files from.
pub fn planner_dir(documents: &Path) -> PathBuf {
    game_dir(documents).join("BuildPlanner")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    NotABuildName(String),
    TooLarge,
    InvalidJson(String),
    NoName,
    Zip(String),
    /// A ZIP with no valid `.build` inside.
    Empty,
    Io(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotABuildName(n) => write!(f, "nome de arquivo inválido: {n}"),
            Self::TooLarge => f.write_str("arquivo grande demais"),
            Self::InvalidJson(e) => write!(f, "JSON inválido ({e})"),
            Self::NoName => f.write_str("a build não tem nome"),
            Self::Zip(e) => write!(f, "ZIP inválido ({e})"),
            Self::Empty => f.write_str("nenhuma build dentro"),
            Self::Io(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<io::Error> for BuildError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// One valid `.build` file, with its bytes as they will be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFile {
    /// Safe file name, ending in `.build`.
    pub file_name: String,
    pub name: String,
    pub author: Option<String>,
    /// The guide page (Mobalytics fills it); groups the files of one guide.
    pub link: Option<String>,
    pub bytes: Vec<u8>,
}

impl BuildFile {
    /// The link, only when it is safe to open in the browser.
    pub fn https_link(&self) -> Option<&str> {
        https_only(self.link.as_deref())
    }
}

fn https_only(link: Option<&str>) -> Option<&str> {
    link.filter(|l| {
        l.len() > "https://".len()
            && l.get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
            && !l.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

/// The last component of `raw` (either slash), when it is a safe `.build` file name.
pub fn safe_file_name(raw: &str) -> Option<String> {
    let last = raw.rsplit(['/', '\\']).next()?.trim();
    let ok = !last.starts_with('.')
        && last.len() > ".build".len()
        && last
            .get(last.len() - 6..)
            .is_some_and(|ext| ext.eq_ignore_ascii_case(".build"))
        && !last
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'));
    ok.then(|| last.to_owned())
}

/// Validates one `.build`: a JSON object with a non-empty string `name`.
///
/// # Errors
/// Bad file name, larger than [`MAX_BUILD_BYTES`], not JSON, or no `name`.
pub fn parse_build(raw_name: &str, bytes: Vec<u8>) -> Result<BuildFile, BuildError> {
    let file_name =
        safe_file_name(raw_name).ok_or_else(|| BuildError::NotABuildName(raw_name.to_owned()))?;
    if bytes.len() as u64 > MAX_BUILD_BYTES {
        return Err(BuildError::TooLarge);
    }
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| BuildError::InvalidJson(e.to_string()))?;
    let text = |key: &str| {
        json.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    if !json.is_object() {
        return Err(BuildError::InvalidJson("não é um objeto".into()));
    }
    let name = text("name").ok_or(BuildError::NoName)?;
    Ok(BuildFile {
        file_name,
        name,
        author: text("author"),
        link: text("link"),
        bytes,
    })
}

/// A downloaded file: one `.build`, or a ZIP of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub source: PathBuf,
    pub modified: SystemTime,
    pub builds: Vec<BuildFile>,
}

impl Package {
    /// The guide links in the package (usually one).
    pub fn links(&self) -> BTreeSet<&str> {
        self.builds
            .iter()
            .filter_map(|b| b.link.as_deref())
            .collect()
    }

    pub fn file_label(&self) -> String {
        self.source
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }
}

fn is_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
}

/// Reads a `.build` or a `.zip` from disk.
///
/// # Errors
/// I/O, size limits, an invalid `.build`, or a ZIP with no valid `.build`.
pub fn read_package(path: &Path) -> Result<Package, BuildError> {
    let meta = fs::metadata(path)?;
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let builds = if is_ext(path, "zip") {
        if meta.len() > MAX_ZIP_BYTES {
            return Err(BuildError::TooLarge);
        }
        read_zip(fs::File::open(path)?)?
    } else {
        if meta.len() > MAX_BUILD_BYTES {
            return Err(BuildError::TooLarge);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        vec![parse_build(&name, fs::read(path)?)?]
    };
    Ok(Package {
        source: path.to_owned(),
        modified,
        builds,
    })
}

/// The valid `.build` entries of a ZIP; invalid ones are skipped.
///
/// # Errors
/// Not a ZIP, or no valid `.build` inside.
pub fn read_zip(reader: impl io::Read + io::Seek) -> Result<Vec<BuildFile>, BuildError> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| BuildError::Zip(e.to_string()))?;
    let mut builds: Vec<BuildFile> = Vec::new();
    for i in 0..zip.len().min(MAX_ZIP_ENTRIES) {
        let Ok(entry) = zip.by_index(i) else { continue };
        let Ok(name) = entry.name().map(std::borrow::Cow::into_owned) else {
            continue;
        };
        if entry.is_dir() || safe_file_name(&name).is_none() {
            continue;
        }
        let mut bytes = Vec::new();
        // One byte over the limit is enough to know it is too large (zip bombs stop here).
        if entry
            .take(MAX_BUILD_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            continue;
        }
        if let Ok(b) = parse_build(&name, bytes) {
            // Two entries with the same file name: the first wins.
            if !builds
                .iter()
                .any(|o| o.file_name.eq_ignore_ascii_case(&b.file_name))
            {
                builds.push(b);
            }
        }
    }
    if builds.is_empty() {
        return Err(BuildError::Empty);
    }
    Ok(builds)
}

/// `.build` and `.zip` files directly in `dir` modified after `since`, newest first. Files that
/// are not valid packages are left out.
pub fn scan_downloads(dir: &Path, since: SystemTime) -> Vec<Package> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Package> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && (is_ext(p, "build") || is_ext(p, "zip")))
        .filter(|p| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= since)
        })
        .filter_map(|p| read_package(&p).ok())
        .collect();
    found.sort_by_key(|p| std::cmp::Reverse(p.modified));
    found
}

/// The valid `.build` files in the `BuildPlanner` folder, by name.
pub fn list_installed(planner: &Path) -> Vec<BuildFile> {
    let Ok(entries) = fs::read_dir(planner) else {
        return Vec::new();
    };
    let mut builds: Vec<BuildFile> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_ext(p, "build"))
        .filter_map(|p| read_package(&p).ok())
        .flat_map(|p| p.builds)
        .collect();
    builds.sort_by_key(|b| b.name.to_lowercase());
    builds
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageStatus {
    New,
    Update,
    Installed,
}

/// What installing `pkg` would change, against the builds in the folder.
pub fn status(pkg: &Package, installed: &[BuildFile]) -> PackageStatus {
    let same_file = |b: &BuildFile| {
        installed
            .iter()
            .find(|i| i.file_name.eq_ignore_ascii_case(&b.file_name))
    };
    let all_equal = pkg
        .builds
        .iter()
        .all(|b| same_file(b).is_some_and(|i| i.bytes == b.bytes));
    if all_equal && stale(pkg, installed).next().is_none() {
        return PackageStatus::Installed;
    }
    let links = pkg.links();
    let related = pkg.builds.iter().any(|b| same_file(b).is_some())
        || installed
            .iter()
            .any(|i| i.link.as_deref().is_some_and(|l| links.contains(l)));
    if related {
        PackageStatus::Update
    } else {
        PackageStatus::New
    }
}

/// Installed builds of the same guide (`link`) that the package no longer has.
fn stale<'a>(pkg: &'a Package, installed: &'a [BuildFile]) -> impl Iterator<Item = &'a BuildFile> {
    let links = pkg.links();
    installed.iter().filter(move |i| {
        i.link.as_deref().is_some_and(|l| links.contains(l))
            && !pkg
                .builds
                .iter()
                .any(|b| b.file_name.eq_ignore_ascii_case(&i.file_name))
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallReport {
    pub written: usize,
    pub unchanged: usize,
    /// Files moved to the backup folder (replaced or no longer in the guide).
    pub backed_up: usize,
    pub backup_dir: Option<PathBuf>,
}

/// Installs `pkg` in `planner`, moving what it replaces to `planner\backup\<stamp>`.
/// `stamp` names the backup folder (see [`stamp`]).
///
/// # Errors
/// I/O errors; files already moved or written stay so (nothing is ever deleted).
pub fn install(pkg: &Package, planner: &Path, stamp: &str) -> Result<InstallReport, BuildError> {
    fs::create_dir_all(planner)?;
    let installed = list_installed(planner);
    let backup = planner.join(BACKUP_DIR).join(stamp);
    let mut report = InstallReport::default();
    for old in stale(pkg, &installed) {
        move_to(&planner.join(&old.file_name), &backup)?;
        report.backed_up += 1;
    }
    for b in &pkg.builds {
        let target = planner.join(&b.file_name);
        match fs::read(&target) {
            Ok(current) if current == b.bytes => {
                report.unchanged += 1;
                continue;
            }
            Ok(_) => {
                move_to(&target, &backup)?;
                report.backed_up += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        write_atomic(&target, &b.bytes)?;
        report.written += 1;
    }
    if report.backed_up > 0 {
        report.backup_dir = Some(backup);
    }
    Ok(report)
}

/// Moves one installed build to `planner\backup\<stamp>`.
///
/// # Errors
/// Bad file name or I/O.
pub fn remove(planner: &Path, file_name: &str, stamp: &str) -> Result<PathBuf, BuildError> {
    let name = safe_file_name(file_name)
        .filter(|n| n == file_name)
        .ok_or_else(|| BuildError::NotABuildName(file_name.to_owned()))?;
    let backup = planner.join(BACKUP_DIR).join(stamp);
    move_to(&planner.join(name), &backup)?;
    Ok(backup)
}

fn move_to(file: &Path, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let name = file.file_name().unwrap_or_default();
    fs::rename(file, dir.join(name))
}

/// Writes to a `.tmp` file next to `target` and renames it, so the game's file watcher never
/// reads half a file (it only looks at `.build`).
fn write_atomic(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = target.with_extension("build.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, target).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// `AAAAMMDD-HHMMSS` (UTC) for backup folders.
pub fn stamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to (year, month, day); Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::*;

    const LINK: &str = "https://mobalytics.gg/poe-2/builds/exemplo";

    fn json(name: &str, link: Option<&str>, extra: &str) -> Vec<u8> {
        let link = link.map_or(String::new(), |l| format!(r#","link":"{l}""#));
        format!(r#"{{"name":"{name}","author":"Autor"{link}{extra}}}"#).into_bytes()
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        let mut w = zip::ZipWriter::new(&mut buf);
        for (name, bytes) in entries {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(bytes).unwrap();
        }
        w.finish().unwrap();
        buf.into_inner()
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kenp-builds-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn package(builds: Vec<BuildFile>) -> Package {
        Package {
            source: PathBuf::from("x.zip"),
            modified: SystemTime::UNIX_EPOCH,
            builds,
        }
    }

    fn build(file: &str, link: Option<&str>, extra: &str) -> BuildFile {
        parse_build(file, json(file, link, extra)).unwrap()
    }

    #[test]
    fn file_names_are_only_the_last_component() {
        assert_eq!(
            safe_file_name("../../Startup/x.build").as_deref(),
            Some("x.build")
        );
        assert_eq!(
            safe_file_name(r"a\b\Early - Ice.BUILD").as_deref(),
            Some("Early - Ice.BUILD")
        );
        for bad in [
            "x.json",
            ".build",
            ".hidden.build",
            "a:b.build",
            "a?.build",
            "dir/",
            "",
        ] {
            assert!(safe_file_name(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn validates_the_json() {
        let b = parse_build("a.build", json("Early", Some(LINK), "")).unwrap();
        assert_eq!(b.name, "Early");
        assert_eq!(b.author.as_deref(), Some("Autor"));
        assert_eq!(b.https_link(), Some(LINK));
        assert_eq!(
            parse_build("a.build", br#"{"name":"  "}"#.to_vec()),
            Err(BuildError::NoName)
        );
        assert!(matches!(
            parse_build("a.build", b"[1]".to_vec()),
            Err(BuildError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_build("a.build", b"nope".to_vec()),
            Err(BuildError::InvalidJson(_))
        ));
        let big = vec![b' '; usize::try_from(MAX_BUILD_BYTES).unwrap() + 1];
        assert_eq!(parse_build("a.build", big), Err(BuildError::TooLarge));
    }

    #[test]
    fn only_https_links_open() {
        let mut b = build("a.build", Some(LINK), "");
        for bad in [
            "file:///C:/x.exe",
            "http://x.com",
            "https://",
            "https://a b",
        ] {
            b.link = Some(bad.into());
            assert_eq!(b.https_link(), None, "{bad}");
        }
    }

    #[test]
    fn zip_keeps_valid_builds_and_skips_the_rest() {
        let ok = json("Early", Some(LINK), "");
        let bytes = zip_of(&[
            ("../evil/Early.build", &ok),
            ("readme.txt", b"hi"),
            ("broken.build", b"{"),
            ("Early.build", &ok), // same name: first wins
        ]);
        let builds = read_zip(Cursor::new(bytes)).unwrap();
        assert_eq!(builds.len(), 1);
        assert_eq!(builds[0].file_name, "Early.build");
        assert_eq!(
            read_zip(Cursor::new(zip_of(&[("a.txt", b"x")]))),
            Err(BuildError::Empty)
        );
    }

    #[test]
    fn scan_finds_recent_packages() {
        let dir = tmp("scan");
        fs::write(dir.join("solo.build"), json("Solo", None, "")).unwrap();
        fs::write(
            dir.join("guia.zip"),
            zip_of(&[("Early.build", &json("Early", Some(LINK), ""))]),
        )
        .unwrap();
        fs::write(dir.join("outro.zip"), zip_of(&[("a.txt", b"x")])).unwrap();
        fs::write(dir.join("notas.txt"), "x").unwrap();
        let found = scan_downloads(&dir, SystemTime::UNIX_EPOCH);
        let mut names: Vec<String> = found.iter().map(Package::file_label).collect();
        names.sort();
        assert_eq!(names, ["guia.zip", "solo.build"]);
        let future = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(scan_downloads(&dir, future), []);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn install_update_and_backup() {
        let planner = tmp("install").join("BuildPlanner");
        let v1 = package(vec![
            build("Early.build", Some(LINK), ""),
            build("End.build", Some(LINK), ""),
        ]);
        assert_eq!(status(&v1, &list_installed(&planner)), PackageStatus::New);
        let r = install(&v1, &planner, "20261203-120000").unwrap();
        assert_eq!((r.written, r.backed_up), (2, 0));
        assert_eq!(r.backup_dir, None);
        assert_eq!(
            status(&v1, &list_installed(&planner)),
            PackageStatus::Installed
        );

        // The guide dropped "Early" and changed "End".
        let v2 = package(vec![build(
            "End.build",
            Some(LINK),
            r#","description":"v2""#,
        )]);
        assert_eq!(
            status(&v2, &list_installed(&planner)),
            PackageStatus::Update
        );
        let r = install(&v2, &planner, "20261204-080000").unwrap();
        assert_eq!((r.written, r.unchanged, r.backed_up), (1, 0, 2));
        let backup = planner.join(BACKUP_DIR).join("20261204-080000");
        assert!(backup.join("Early.build").is_file());
        assert!(backup.join("End.build").is_file());
        let left: Vec<String> = list_installed(&planner)
            .into_iter()
            .map(|b| b.file_name)
            .collect();
        assert_eq!(left, ["End.build"]);
        assert!(
            !planner.join("End.build.tmp").exists(),
            "no temporary file left"
        );

        // Same package again: nothing written.
        let r = install(&v2, &planner, "20261204-090000").unwrap();
        assert_eq!((r.written, r.unchanged, r.backed_up), (0, 1, 0));

        // Another guide does not touch this one.
        let other = package(vec![build("Other.build", Some("https://poe.ninja/x"), "")]);
        assert_eq!(
            status(&other, &list_installed(&planner)),
            PackageStatus::New
        );
        install(&other, &planner, "20261204-100000").unwrap();
        assert_eq!(list_installed(&planner).len(), 2);

        let moved = remove(&planner, "Other.build", "20261204-110000").unwrap();
        assert!(moved.join("Other.build").is_file());
        assert!(remove(&planner, "../x.build", "s").is_err());
        let _ = fs::remove_dir_all(planner.parent().unwrap());
    }

    #[test]
    fn stamps_are_utc_dates() {
        assert_eq!(stamp(SystemTime::UNIX_EPOCH), "19700101-000000");
        // 2026-12-03 15:04:05 UTC
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_310_245);
        assert_eq!(stamp(t), "20261203-150405");
    }
}
