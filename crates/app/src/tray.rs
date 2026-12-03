//! Tray icon with "Configurações" and "Sair", plus "Nova versão X disponível" when there is one.
//!
//! Governing: SPEC-0005 (shell), SPEC-0006 REQ "Aviso de versão nova". The tray works even when
//! the game is not focused, so the player can always reach the settings and quit without a
//! terminal.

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
    icon: TrayIcon,
    menu: Menu,
    /// Added to the menu only once a new version is found.
    update: MenuItem,
    update_shown: bool,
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
        let update = MenuItem::new("", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &PredefinedMenuItem::separator(), &quit])
            .ok()?;
        let icon = TrayIconBuilder::new()
            .with_tooltip("KenpOverlay")
            .with_icon(copper_diamond())
            .with_menu(Box::new(menu.clone()))
            .build()
            .ok()?;
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        let update_id = update.id().clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            // The update itself is confirmed in the settings menu (ADR-0008).
            if ev.id == open_id || ev.id == update_id {
                on_action(TrayAction::OpenMenu);
            } else if ev.id == quit_id {
                on_action(TrayAction::Quit);
            }
        })));
        Some(Self {
            icon,
            menu,
            update,
            update_shown: false,
        })
    }

    /// Shows "Nova versão X disponível" at the top of the menu and in the tooltip.
    pub fn show_update(&mut self, version: &str) {
        if self.update_shown {
            return;
        }
        let text = format!("Nova versão {version} disponível");
        self.update.set_text(&text);
        if self.menu.insert(&self.update, 0).is_ok() {
            self.update_shown = true;
        }
        let _ = self.icon.set_tooltip(Some(format!("KenpOverlay · {text}")));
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
