//! User settings, saved as JSON next to the progress file.
//!
//! Governing: SPEC-0005 REQ "Atalhos" (configurable, may be left blank),
//! REQ "Janelas de overlay" (position persisted), SPEC-0002 (optional / league-start steps).

use std::path::{Path, PathBuf};

use eframe::egui::Key;
use serde::{Deserialize, Serialize};
use vibe_platform::win::Hotkey;

/// A key chord as stored in settings (`key` is egui's key name, e.g. `Right`, `O`, `F7`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyChord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Empty = disabled.
    pub key: String,
}

impl KeyChord {
    fn new(key: Key) -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            key: key.name().to_owned(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }

    /// "Ctrl+Shift+ArrowRight", or "—" when disabled.
    pub fn label(&self) -> String {
        if self.is_empty() {
            return "—".into();
        }
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        let key = match self.key.as_str() {
            "Right" | "ArrowRight" => "seta direita",
            "Left" | "ArrowLeft" => "seta esquerda",
            "Up" | "ArrowUp" => "seta cima",
            "Down" | "ArrowDown" => "seta baixo",
            other => other,
        };
        parts.push(key);
        parts.join("+")
    }

    /// Compact "previous/next" label for the HUD footer: "Ctrl+Shift+esq./dir." when both use
    /// the same modifiers, otherwise both full labels.
    pub fn pair_label(&self, next: &KeyChord) -> String {
        let short = |k: &str| match k {
            "Left" | "ArrowLeft" => "esq.".to_owned(),
            "Right" | "ArrowRight" => "dir.".to_owned(),
            other => other.to_owned(),
        };
        if self.is_empty()
            || next.is_empty()
            || (self.ctrl, self.shift, self.alt) != (next.ctrl, next.shift, next.alt)
        {
            return format!("{} / {}", self.label(), next.label());
        }
        let mut mods = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.shift, "Shift+"),
            (self.alt, "Alt+"),
        ] {
            if on {
                mods.push_str(name);
            }
        }
        format!("{mods}{}/{}", short(&self.key), short(&next.key))
    }

    pub fn to_hotkey(&self, id: i32) -> Option<Hotkey> {
        let vk = Key::from_name(&self.key).and_then(vk_for)?;
        Some(Hotkey {
            id,
            ctrl: self.ctrl,
            shift: self.shift,
            alt: self.alt,
            vk,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkeys {
    pub next: KeyChord,
    pub prev: KeyChord,
    pub menu: KeyChord,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            next: KeyChord::new(Key::ArrowRight),
            prev: KeyChord::new(Key::ArrowLeft),
            menu: KeyChord::new(Key::O),
        }
    }
}

// Independent on/off options the player toggles in the menu, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub show_optionals: bool,
    pub league_start: bool,
    /// Top-left corner of the HUD, in logical points. `None` = top-right default.
    pub hud_pos: Option<[f32; 2]>,
    /// Hotkey reminder line at the bottom of the HUD (off: the HUD stays compact).
    pub show_hotkey_hint: bool,
    /// Experience band line (ADR-0007). Also shown alone in maps, outside the campaign.
    pub show_xp: bool,
    /// One request to the GitHub releases at startup (ADR-0008); off = no network at all.
    pub check_updates: bool,
    pub hotkeys: Hotkeys,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            show_optionals: false,
            league_start: true,
            hud_pos: None,
            show_hotkey_hint: false,
            show_xp: true,
            check_updates: true,
            hotkeys: Hotkeys::default(),
        }
    }
}

impl Settings {
    /// `%APPDATA%\KenpOverlay\settings.json`.
    pub fn default_path() -> Option<PathBuf> {
        crate::progress::app_dir().map(|d| d.join("settings.json"))
    }

    /// Missing or corrupt file = defaults (never blocks the app).
    pub fn load(path: Option<&Path>) -> Self {
        path.and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: Option<&Path>) {
        let Some(path) = path else { return };
        let Ok(json) = serde_json::to_string_pretty(self) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Windows virtual-key code for the keys a hotkey may use. Others are refused in the menu.
pub fn vk_for(key: Key) -> Option<u32> {
    let name = key.name();
    // Letters and digits: VK code = ASCII code.
    if name.len() == 1 {
        let c = name.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(u32::from(c));
        }
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=12).contains(&n)
    {
        return Some(0x6F + n); // VK_F1 = 0x70
    }
    Some(match key {
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::End => 0x23,
        Key::Home => 0x24,
        Key::Insert => 0x2D,
        Key::Delete => 0x2E,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_vk_codes() {
        let h = Hotkeys::default();
        assert_eq!(h.next.to_hotkey(1).unwrap().vk, 0x27);
        assert_eq!(h.menu.to_hotkey(3).unwrap().vk, u32::from(b'O'));
        assert_eq!(vk_for(Key::F7), Some(0x76));
        assert_eq!(vk_for(Key::Num5), Some(u32::from(b'5')));
        assert_eq!(vk_for(Key::Space), None);
        assert_eq!(h.next.label(), "Ctrl+Shift+seta direita");
        assert_eq!(h.prev.pair_label(&h.next), "Ctrl+Shift+esq./dir.");
    }

    #[test]
    fn disabled_chord_has_no_hotkey() {
        let c = KeyChord {
            ctrl: false,
            shift: false,
            alt: false,
            key: String::new(),
        };
        assert!(c.to_hotkey(1).is_none());
        assert_eq!(c.label(), "—");
    }

    #[test]
    fn roundtrip_and_partial_file() {
        let p = std::env::temp_dir().join(format!("vibe-settings-{}.json", std::process::id()));
        let s = Settings {
            show_optionals: true,
            hud_pos: Some([10.0, 20.0]),
            ..Settings::default()
        };
        s.save(Some(&p));
        assert_eq!(Settings::load(Some(&p)), s);
        // An older file without new fields still loads, with defaults for the rest.
        std::fs::write(&p, r#"{"show_optionals": true}"#).unwrap();
        let loaded = Settings::load(Some(&p));
        assert!(loaded.show_optionals);
        assert_eq!(loaded.hotkeys, Hotkeys::default());
        let _ = std::fs::remove_file(p);
    }
}
