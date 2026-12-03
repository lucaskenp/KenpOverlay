//! Windows shell: the user's Documents and Downloads folders, and opening a guide link in the
//! default browser.
//!
//! Governing: ADR-0009 (Known Folders, so a Documents folder moved to `OneDrive` is found; links
//! opened only when `https://`), SPEC-0007 REQ "Pastas", REQ "Builds instaladas".
#![allow(unsafe_code)] // Win32 FFI, see SAFETY notes.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Documents, FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, w};

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` points to a valid GUID; the returned buffer is a NUL-terminated wide string
    // owned by us, read once and then freed with `CoTaskMemFree` as the API requires.
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = OsString::from_wide(p.as_wide());
        CoTaskMemFree(Some(p.0.cast()));
        Some(PathBuf::from(path))
    }
}

/// The user's Documents folder (follows `OneDrive` redirection).
pub fn documents_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Documents)
}

/// The user's Downloads folder.
pub fn downloads_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}

/// Opens an `https://` URL in the default browser. Anything else is refused (`false`).
pub fn open_https(url: &str) -> bool {
    let ok = url.len() > 8
        && url
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    if !ok {
        return false;
    }
    // SAFETY: all strings are valid NUL-terminated wide strings that outlive the call; no
    // window handle is passed.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success.
    r.0 as usize > 32
}
