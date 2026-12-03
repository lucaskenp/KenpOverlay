//! Build Planner section of the menu: what is installed, what was found in Downloads, and the
//! player's install / remove / open-guide clicks. File work lives in `vibe_platform::builds`.
//!
//! Governing: ADR-0009 (import the file downloaded in the browser, no network, backup instead of
//! delete), SPEC-0007.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use vibe_platform::builds::{self, BuildFile, Package, PackageStatus};

/// Most packages shown from Downloads (newest first).
const MAX_FOUND: usize = 5;

#[derive(Debug, Default)]
pub struct Builds {
    planner: Option<PathBuf>,
    downloads: Option<PathBuf>,
    pub installed: Vec<BuildFile>,
    pub found: Vec<(Package, PackageStatus)>,
    /// Result of the last click: text and whether it is an error.
    pub message: Option<(String, bool)>,
}

impl Builds {
    /// `planner` / `downloads` override the Windows folders (tests without touching the real ones).
    pub fn new(planner: Option<PathBuf>, downloads: Option<PathBuf>) -> Self {
        Self {
            planner: planner.or_else(default_planner),
            downloads: downloads.or_else(default_downloads),
            ..Self::default()
        }
    }

    /// The game created `My Games\Path of Exile 2` (SPEC-0007 REQ "Pastas": never create it).
    pub fn game_ready(&self) -> bool {
        self.planner
            .as_deref()
            .and_then(Path::parent)
            .is_some_and(Path::is_dir)
    }

    pub fn has_downloads(&self) -> bool {
        self.downloads.as_deref().is_some_and(Path::is_dir)
    }

    /// Re-reads both folders. Called when the menu opens and on "Procurar de novo".
    pub fn refresh(&mut self) {
        self.installed = self
            .planner
            .as_deref()
            .map_or_else(Vec::new, builds::list_installed);
        let since = SystemTime::now()
            .checked_sub(builds::SCAN_WINDOW)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        self.found = self
            .downloads
            .as_deref()
            .map_or_else(Vec::new, |d| builds::scan_downloads(d, since))
            .into_iter()
            .take(MAX_FOUND)
            .map(|p| {
                let s = builds::status(&p, &self.installed);
                (p, s)
            })
            .collect();
    }

    pub fn install(&mut self, index: usize) {
        let (Some(planner), Some((pkg, _))) = (self.planner.clone(), self.found.get(index)) else {
            return;
        };
        if !self.game_ready() {
            return;
        }
        let stamp = builds::stamp(SystemTime::now());
        self.message = Some(match builds::install(pkg, &planner, &stamp) {
            Ok(r) => (install_message(&r), false),
            Err(e) => (format!("Não foi possível instalar: {e}."), true),
        });
        self.refresh();
    }

    pub fn remove(&mut self, index: usize) {
        let (Some(planner), Some(b)) = (self.planner.clone(), self.installed.get(index)) else {
            return;
        };
        let stamp = builds::stamp(SystemTime::now());
        self.message = Some(match builds::remove(&planner, &b.file_name, &stamp) {
            Ok(_) => (format!("\"{}\" foi para a pasta backup.", b.name), false),
            Err(e) => (format!("Não foi possível remover: {e}."), true),
        });
        self.refresh();
    }

    pub fn open_guide(&mut self, index: usize) {
        let Some(link) = self.installed.get(index).and_then(BuildFile::https_link) else {
            return;
        };
        if !open_link(link) {
            self.message = Some(("Não foi possível abrir o navegador.".into(), true));
        }
    }
}

pub fn status_label(s: PackageStatus) -> &'static str {
    match s {
        PackageStatus::New => "nova",
        PackageStatus::Update => "atualização",
        PackageStatus::Installed => "já instalada",
    }
}

fn install_message(r: &builds::InstallReport) -> String {
    let mut text = match r.written {
        0 => "Nada mudou: as builds já estavam instaladas".to_owned(),
        1 => "1 build instalada".to_owned(),
        n => format!("{n} builds instaladas"),
    };
    if r.backed_up > 0 {
        let _ = write!(
            text,
            "; {} {} para a pasta backup",
            r.backed_up,
            if r.backed_up == 1 {
                "antiga foi"
            } else {
                "antigas foram"
            }
        );
    }
    text.push('.');
    text
}

#[cfg(windows)]
fn default_planner() -> Option<PathBuf> {
    vibe_platform::shell::documents_dir().map(|d| builds::planner_dir(&d))
}

#[cfg(windows)]
fn default_downloads() -> Option<PathBuf> {
    vibe_platform::shell::downloads_dir()
}

#[cfg(windows)]
fn open_link(link: &str) -> bool {
    vibe_platform::shell::open_https(link)
}

#[cfg(not(windows))]
fn default_planner() -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn default_downloads() -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn open_link(_: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages() {
        let r = builds::InstallReport {
            written: 6,
            backed_up: 2,
            ..Default::default()
        };
        assert_eq!(
            install_message(&r),
            "6 builds instaladas; 2 antigas foram para a pasta backup."
        );
        assert_eq!(
            install_message(&builds::InstallReport::default()),
            "Nada mudou: as builds já estavam instaladas."
        );
    }

    #[test]
    fn missing_game_folder_blocks_install() {
        let dir = std::env::temp_dir().join(format!("kenp-app-builds-{}", std::process::id()));
        let b = Builds::new(Some(dir.join("nao-existe").join("BuildPlanner")), None);
        assert!(!b.game_ready());
    }
}
