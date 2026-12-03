//! Finds PoE2's `Client.txt` in the usual install folders.
//!
//! Governing: SPEC-0001 REQ "Localização do Client.txt".
//! Order: Steam libraries listed in `libraryfolders.vdf`, the default Steam folder, then the
//! standalone client folders. The caller lets the player pick another path when none exists.

use std::path::{Path, PathBuf};

const STEAM_GAME_DIR: &str = r"steamapps\common\Path of Exile 2";
const LOG_REL: &str = r"logs\Client.txt";

/// Library roots from Steam's `steamapps\libraryfolders.vdf` (`"path"  "D:\\SteamLibrary"`).
pub fn parse_steam_libraries(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix("\"path\"")?.trim();
            let value = rest.strip_prefix('"')?.strip_suffix('"')?;
            Some(PathBuf::from(value.replace(r"\\", r"\")))
        })
        .collect()
}

/// Every place `Client.txt` may be, most likely first, without duplicates.
/// `steam_root` is the Steam install folder; `program_files_x86` / `program_files` the system
/// folders. Pure: the caller reads `libraryfolders.vdf` and passes its text.
pub fn client_log_candidates(
    steam_root: &Path,
    libraryfolders_vdf: Option<&str>,
    program_files_x86: &Path,
    program_files: &Path,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = libraryfolders_vdf.map_or_else(Vec::new, parse_steam_libraries);
    roots.push(steam_root.to_path_buf());

    let mut out: Vec<PathBuf> = roots
        .iter()
        .map(|r| r.join(STEAM_GAME_DIR).join(LOG_REL))
        .collect();
    for pf in [program_files_x86, program_files] {
        out.push(
            pf.join(r"Grinding Gear Games\Path of Exile 2")
                .join(LOG_REL),
        );
    }

    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.to_string_lossy().to_ascii_lowercase()));
    out
}

/// First existing `Client.txt` on this machine, using the default Windows folders.
pub fn find_client_log() -> Option<PathBuf> {
    let pf86 = PathBuf::from(
        std::env::var_os("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into()),
    );
    let pf = PathBuf::from(
        std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into()),
    );
    let steam = pf86.join("Steam");
    let vdf = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")).ok();
    client_log_candidates(&steam, vdf.as_deref(), &pf86, &pf)
        .into_iter()
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VDF: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;

    #[test]
    fn parses_library_paths() {
        assert_eq!(
            parse_steam_libraries(VDF),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary")
            ]
        );
    }

    #[test]
    fn candidates_in_order_without_duplicates() {
        let c = client_log_candidates(
            Path::new(r"C:\Program Files (x86)\Steam"),
            Some(VDF),
            Path::new(r"C:\Program Files (x86)"),
            Path::new(r"C:\Program Files"),
        );
        let s: Vec<String> = c.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(
            s,
            [
                r"C:\Program Files (x86)\Steam\steamapps\common\Path of Exile 2\logs\Client.txt",
                r"D:\SteamLibrary\steamapps\common\Path of Exile 2\logs\Client.txt",
                r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile 2\logs\Client.txt",
                r"C:\Program Files\Grinding Gear Games\Path of Exile 2\logs\Client.txt",
            ]
        );
    }

    #[test]
    fn no_vdf_still_has_defaults() {
        let c = client_log_candidates(
            Path::new(r"E:\Steam"),
            None,
            Path::new(r"C:\PF86"),
            Path::new(r"C:\PF"),
        );
        assert_eq!(c.len(), 3);
    }
}
