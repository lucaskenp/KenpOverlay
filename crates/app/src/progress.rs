//! Per-character guide progress, saved as JSON.
//!
//! Governing: SPEC-0002 REQ "Progresso persistido por personagem".
//! Stored by step ID (never by index), so editing the guide keeps players' progress.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// `%APPDATA%\KenpOverlay`.
pub fn app_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| Path::new(&d).join("KenpOverlay"))
}

/// The app was first called VibeFinance: copy its saved files once, so nobody loses progress.
pub fn migrate_legacy_dir() {
    let (Some(appdata), Some(new)) = (std::env::var_os("APPDATA"), app_dir()) else {
        return;
    };
    let old = Path::new(&appdata).join("VibeFinance");
    if new.exists() || !old.is_dir() {
        return;
    }
    if std::fs::create_dir_all(&new).is_ok() {
        for name in ["progress.json", "settings.json"] {
            let _ = std::fs::copy(old.join(name), new.join(name));
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterProgress {
    pub step_id: String,
    #[serde(default)]
    pub missed: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FileFormat {
    version: u32,
    characters: BTreeMap<String, CharacterProgress>,
}

#[derive(Debug)]
pub struct ProgressStore {
    path: Option<PathBuf>,
    data: FileFormat,
}

impl ProgressStore {
    /// Loads from `path`. A missing or corrupt file starts empty (never blocks the app).
    pub fn open(path: Option<PathBuf>) -> Self {
        let data = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(FileFormat {
                version: 1,
                characters: BTreeMap::new(),
            });
        Self { path, data }
    }

    /// `%APPDATA%\KenpOverlay\progress.json`.
    pub fn default_path() -> Option<PathBuf> {
        app_dir().map(|d| d.join("progress.json"))
    }

    pub fn get(&self, character: &str) -> Option<&CharacterProgress> {
        self.data.characters.get(character)
    }

    /// Updates and writes to disk only when something changed.
    pub fn set(&mut self, character: &str, progress: CharacterProgress) {
        if self.data.characters.get(character) == Some(&progress) {
            return;
        }
        self.data.characters.insert(character.to_owned(), progress);
        self.save();
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let Ok(json) = serde_json::to_string_pretty(&self.data) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Write-then-rename: a crash mid-write never leaves a half file.
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_corrupt_file() {
        let path = std::env::temp_dir().join(format!("vibe-progress-{}.json", std::process::id()));
        let mut s = ProgressStore::open(Some(path.clone()));
        s.set(
            "Ana",
            CharacterProgress {
                step_id: "a1-clearfell".into(),
                missed: vec!["x".into()],
            },
        );
        let s2 = ProgressStore::open(Some(path.clone()));
        assert_eq!(s2.get("Ana").unwrap().step_id, "a1-clearfell");

        std::fs::write(&path, "{ not json").unwrap();
        assert!(ProgressStore::open(Some(path.clone())).get("Ana").is_none());
        let _ = std::fs::remove_file(path);
    }
}
