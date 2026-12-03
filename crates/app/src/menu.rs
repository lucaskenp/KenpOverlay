//! Settings menu: guide options, HUD position, hotkeys, quit.
//!
//! Governing: SPEC-0005 REQ "Atalhos" (configurable, blank = disabled), REQ "Janelas de overlay"
//! (edit mode to move the HUD, position persisted); SPEC-0006 (update notice; install only on
//! the player's click).

use eframe::egui::{self, Color32, CornerRadius, Event, Frame, Margin, RichText, Stroke};

use crate::settings::{KeyChord, Settings, vk_for};
use crate::updates::UpdateState;

pub const WIDTH: f32 = 480.0;

const BG: Color32 = Color32::from_rgb(14, 12, 10);
const BORDER: Color32 = Color32::from_rgb(120, 72, 36);
const COPPER: Color32 = Color32::from_rgb(232, 150, 72);
const MUTED: Color32 = Color32::from_rgb(150, 144, 136);
const WARN: Color32 = Color32::from_rgb(255, 110, 90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    None,
    Close,
    /// Settings were edited: apply and save.
    Changed,
    MoveHud,
    ResetHudPosition,
    CheckUpdates,
    InstallUpdate,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Next,
    Prev,
    Menu,
}

#[derive(Debug, Default)]
pub struct MenuState {
    capturing: Option<Which>,
    error: Option<String>,
}

impl MenuState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Draws the menu; returns the action and the height used.
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        updates: &UpdateState,
    ) -> (MenuAction, f32) {
        let mut action = MenuAction::None;
        if self.capturing.is_some() {
            if let Some(a) = self.capture_key(ui, settings) {
                action = a;
            }
        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = MenuAction::Close;
        }

        let resp = Frame::NONE
            .fill(BG)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(WIDTH - 30.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    RichText::new("KenpOverlay · Configurações")
                        .color(COPPER)
                        .size(16.0)
                        .strong(),
                );

                section(ui, "Guia da campanha");
                if ui
                    .checkbox(&mut settings.show_optionals, "Mostrar passos opcionais")
                    .changed()
                {
                    action = MenuAction::Changed;
                }
                if ui
                    .checkbox(
                        &mut settings.league_start,
                        "Início de liga (mostrar passos de liga nova)",
                    )
                    .changed()
                {
                    action = MenuAction::Changed;
                }

                section(ui, "HUD");
                if ui
                    .checkbox(&mut settings.show_hotkey_hint, "Mostrar atalhos no HUD")
                    .changed()
                {
                    action = MenuAction::Changed;
                }
                if ui
                    .checkbox(
                        &mut settings.show_xp,
                        "Mostrar faixa de XP (também nos mapas)",
                    )
                    .changed()
                {
                    action = MenuAction::Changed;
                }
                ui.horizontal(|ui| {
                    if ui.button("Posicionar HUD").clicked() {
                        action = MenuAction::MoveHud;
                    }
                    if settings.hud_pos.is_some() && ui.button("Voltar ao padrão").clicked() {
                        action = MenuAction::ResetHudPosition;
                    }
                });

                section(ui, "Atalhos (só funcionam com o jogo em foco)");
                if let Some(a) = self.hotkeys_section(ui, settings) {
                    action = a;
                }

                section(ui, "Atualizações");
                if let Some(a) = updates_section(ui, settings, updates) {
                    action = a;
                }

                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Fechar (Esc)").clicked() {
                        action = MenuAction::Close;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(RichText::new("Sair do overlay").color(WARN))
                            .clicked()
                        {
                            action = MenuAction::Quit;
                        }
                    });
                });
            });
        (action, resp.response.rect.height())
    }

    fn hotkeys_section(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
    ) -> Option<MenuAction> {
        let mut action = None;
        egui::Grid::new("hotkeys")
            .num_columns(3)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (which, label) in [
                    (Which::Next, "Próximo passo"),
                    (Which::Prev, "Passo anterior"),
                    (Which::Menu, "Abrir este menu"),
                ] {
                    if let Some(a) = self.hotkey_row(ui, settings, which, label) {
                        action = Some(a);
                    }
                    ui.end_row();
                }
            });
        if let Some(err) = &self.error {
            ui.label(RichText::new(err).color(WARN).size(12.0));
        }
        action
    }

    fn hotkey_row(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        which: Which,
        label: &str,
    ) -> Option<MenuAction> {
        let mut action = None;
        ui.label(label);
        let waiting = self.capturing == Some(which);
        let text = if waiting {
            "Aperte a combinação…".to_owned()
        } else {
            chord(settings, which).label()
        };
        ui.label(RichText::new(text).color(if waiting { COPPER } else { MUTED }));
        ui.horizontal(|ui| {
            if !waiting && ui.small_button("Alterar").clicked() {
                self.capturing = Some(which);
                self.error = None;
            }
            if !waiting && !chord(settings, which).is_empty() && ui.small_button("Limpar").clicked()
            {
                chord_mut(settings, which).key.clear();
                action = Some(MenuAction::Changed);
            }
        });
        action
    }

    /// While waiting for a chord: the next key press with a modifier (or an F-key) is taken;
    /// Esc cancels.
    fn capture_key(&mut self, ui: &egui::Ui, settings: &mut Settings) -> Option<MenuAction> {
        let which = self.capturing?;
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            else {
                continue;
            };
            if key == egui::Key::Escape {
                self.capturing = None;
                return None;
            }
            if vk_for(key).is_none() {
                self.error = Some(format!("A tecla {} não pode ser usada.", key.name()));
                continue;
            }
            let is_f_key = key.name().starts_with('F') && key.name().len() > 1;
            if !(modifiers.ctrl || modifiers.alt || modifiers.shift || is_f_key) {
                self.error = Some("Use Ctrl, Shift ou Alt junto (ou uma tecla F1–F12), para não brigar com o jogo.".into());
                continue;
            }
            let new = KeyChord {
                ctrl: modifiers.ctrl,
                shift: modifiers.shift,
                alt: modifiers.alt,
                key: key.name().to_owned(),
            };
            let others = [Which::Next, Which::Prev, Which::Menu]
                .into_iter()
                .filter(|w| *w != which);
            if others.into_iter().any(|w| *chord(settings, w) == new) {
                self.error = Some(format!("{} já está em uso em outro atalho.", new.label()));
                continue;
            }
            *chord_mut(settings, which) = new;
            self.capturing = None;
            self.error = None;
            return Some(MenuAction::Changed);
        }
        None
    }
}

fn updates_section(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    updates: &UpdateState,
) -> Option<MenuAction> {
    let mut action = None;
    if ui
        .checkbox(
            &mut settings.check_updates,
            "Procurar atualizações ao iniciar",
        )
        .changed()
    {
        action = Some(MenuAction::Changed);
    }
    let color = match updates {
        UpdateState::Available(_) => COPPER,
        UpdateState::Failed(_) => WARN,
        _ => MUTED,
    };
    ui.label(RichText::new(updates.label()).color(color).size(12.0));
    ui.horizontal(|ui| {
        if updates.available().is_some() {
            if ui
                .button(RichText::new("Atualizar agora").color(COPPER))
                .clicked()
            {
                action = Some(MenuAction::InstallUpdate);
            }
        } else if !updates.busy() && ui.button("Procurar agora").clicked() {
            action = Some(MenuAction::CheckUpdates);
        }
    });
    action
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).color(COPPER).size(13.0));
}

fn chord(s: &Settings, w: Which) -> &KeyChord {
    match w {
        Which::Next => &s.hotkeys.next,
        Which::Prev => &s.hotkeys.prev,
        Which::Menu => &s.hotkeys.menu,
    }
}

fn chord_mut(s: &mut Settings, w: Which) -> &mut KeyChord {
    match w {
        Which::Next => &mut s.hotkeys.next,
        Which::Prev => &mut s.hotkeys.prev,
        Which::Menu => &mut s.hotkeys.menu,
    }
}
