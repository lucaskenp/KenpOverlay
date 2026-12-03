//! Tray icon with "Configurações" and "Sair".
//!
//! Governing: SPEC-0005 (shell). The tray works even when the game is not focused, so the player
//! can always reach the settings and quit without a terminal.

use std::sync::Arc;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenMenu,
    Quit,
}

/// Keeps the icon alive (dropping it removes it from the tray).
pub struct Tray {
    _icon: TrayIcon,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
}

impl Tray {
    /// Must run on the UI thread (it owns the Windows message loop). `on_action` is called from
    /// the menu handler (with a handler set, the crate's own event queue stays empty).
    pub fn new(on_action: impl Fn(TrayAction) + Send + Sync + 'static) -> Option<Self> {
        let open = MenuItem::new("Configurações", true, None);
        let quit = MenuItem::new("Sair", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &quit])
            .ok()?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("KenpOverlay")
            .with_icon(copper_diamond())
            .with_menu(Box::new(menu))
            .build()
            .ok()?;
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            if ev.id == open_id {
                on_action(TrayAction::OpenMenu);
            } else if ev.id == quit_id {
                on_action(TrayAction::Quit);
            }
        })));
        Some(Self { _icon: icon })
    }
}

/// 32x32 copper diamond, drawn in code (no image file to ship).
fn copper_diamond() -> Icon {
    const N: u32 = 32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let d = x.abs_diff(N / 2) + y.abs_diff(N / 2);
            let px: [u8; 4] = if d <= 13 {
                [232, 150, 72, 255]
            } else {
                [0, 0, 0, 0]
            };
            rgba.extend_from_slice(&px);
        }
    }
    Icon::from_rgba(rgba, N, N).expect("valid icon size")
}
