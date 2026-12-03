//! Campaign HUD drawing. Reads a `HudView`, never the engine.
//!
//! Governing: SPEC-0002 (current step, important rewards highlighted, level warning, upcoming),
//! SPEC-0005 (overlay readable over the game: dark background, large light text).

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};

use vibe_core::xp::XpStatus;

use crate::session::{HudView, RewardIcon, StepView, XpView};

pub const WIDTH: f32 = 380.0;

const BG: Color32 = Color32::from_rgba_premultiplied(10, 9, 8, 246);
const BORDER: Color32 = Color32::from_rgb(120, 72, 36);
const COPPER: Color32 = Color32::from_rgb(232, 150, 72);
const TEXT: Color32 = Color32::from_rgb(236, 232, 224);
const MUTED: Color32 = Color32::from_rgb(150, 144, 136);
const REWARD: Color32 = Color32::from_rgb(255, 196, 92);
const WARN: Color32 = Color32::from_rgb(255, 110, 90);
const ITEM: Color32 = Color32::from_rgb(196, 190, 180);

/// Draws the HUD and returns the height it used. `footer` (the hotkey reminder) is optional.
/// Outside the campaign only the experience line is drawn (when `show_xp`).
pub fn draw(ui: &mut egui::Ui, view: &HudView, footer: Option<&str>, show_xp: bool) -> f32 {
    panel(ui, |ui| {
        if view.in_campaign {
            body(ui, view);
        }
        if show_xp && let Some(xp) = &view.xp {
            if view.in_campaign {
                ui.add_space(2.0);
            }
            xp_line(ui, xp);
        }
        if let Some(footer) = footer {
            ui.label(RichText::new(footer).color(MUTED).size(10.0));
        }
    })
}

/// "XP 97% · área nv 45 · você nv 39, 1 abaixo da faixa" plus a thin bar of the multiplier.
fn xp_line(ui: &mut egui::Ui, xp: &XpView) {
    let color = match xp.status {
        XpStatus::Ideal => Color32::from_rgb(110, 200, 90),
        _ if xp.multiplier >= 0.7 => Color32::from_rgb(240, 200, 80),
        _ => WARN,
    };
    ui.label(RichText::new(&xp.text).color(color).size(13.0));
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), Color32::from_rgb(40, 36, 32));
    #[allow(clippy::cast_possible_truncation)] // 0.01..=1.0
    let fill = egui::Rect::from_min_size(
        rect.min,
        egui::vec2(rect.width() * xp.multiplier as f32, rect.height()),
    );
    painter.rect_filled(fill, CornerRadius::same(2), color);
}

/// The HUD with a banner on top and extra controls below (used to position it).
pub fn draw_with_banner(
    ui: &mut egui::Ui,
    view: &HudView,
    banner: &str,
    extra: impl FnOnce(&mut egui::Ui),
) -> f32 {
    panel(ui, |ui| {
        ui.label(RichText::new(banner).color(REWARD).size(14.0).strong());
        body(ui, view);
        extra(ui);
    })
}

fn panel(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) -> f32 {
    let resp = Frame::NONE
        .fill(BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(WIDTH - 26.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            contents(ui);
        });
    resp.response.rect.height()
}

fn body(ui: &mut egui::Ui, view: &HudView) {
    match &view.current {
        Some(step) => draw_current(ui, view, step),
        None => {
            ui.label(RichText::new("Aguardando o jogo…").color(MUTED));
        }
    }
}

fn draw_current(ui: &mut egui::Ui, view: &HudView, step: &StepView) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&step.title).color(COPPER).size(13.0).strong());
        if let Some(c) = &view.character {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(c).color(MUTED).size(12.0));
            });
        }
    });
    for task in &step.tasks {
        let color = if task.optional { MUTED } else { TEXT };
        let text = if task.optional {
            format!("{} (opcional)", task.text)
        } else {
            task.text.clone()
        };
        ui.horizontal_top(|ui| {
            ui.label(RichText::new("›").color(COPPER).size(15.0).strong());
            ui.add(egui::Label::new(RichText::new(text).color(color).size(15.0)).wrap());
        });
        if let Some(r) = &task.reward {
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                reward_icon(ui, r.icon);
                // Permanent gains stand out; one-off items (gems, rings) are quieter.
                let color = if r.icon == RewardIcon::Item {
                    ITEM
                } else {
                    REWARD
                };
                ui.label(RichText::new(&r.label).color(color).size(14.0).strong());
            });
        }
    }
    if let Some(gap) = view.level_gap {
        ui.label(
            RichText::new(format!("! {gap:.0} níveis abaixo da próxima área"))
                .color(WARN)
                .size(13.0),
        );
    }
    if !view.missed.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new("Pendente:").color(WARN).size(12.0));
        for m in view.missed.iter().take(3) {
            ui.label(RichText::new(format!("· {m}")).color(REWARD).size(12.0));
        }
    }
    if !view.upcoming.is_empty() {
        ui.add_space(4.0);
        ui.separator();
        for next in &view.upcoming {
            let star = if next.important { "  »" } else { "" };
            ui.label(
                RichText::new(format!("Depois: {}{star}", next.title))
                    .color(MUTED)
                    .size(12.0),
            );
        }
    }
}

/// Small diamond in the reward's colour (drawn, because the font has no icon glyphs).
fn reward_icon(ui: &mut egui::Ui, icon: RewardIcon) {
    let color = match icon {
        RewardIcon::Passive => Color32::from_rgb(110, 200, 90),
        RewardIcon::Fire => Color32::from_rgb(235, 80, 50),
        RewardIcon::Cold => Color32::from_rgb(90, 170, 255),
        RewardIcon::Lightning => Color32::from_rgb(250, 215, 70),
        RewardIcon::Chaos => Color32::from_rgb(200, 90, 200),
        RewardIcon::Spirit => Color32::from_rgb(170, 130, 255),
        RewardIcon::Life => Color32::from_rgb(200, 40, 50),
        RewardIcon::Mana => Color32::from_rgb(60, 110, 230),
        RewardIcon::Unlock => COPPER,
        RewardIcon::Item => Color32::from_rgb(170, 170, 170),
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let c = rect.center();
    let r = 5.5;
    let points = vec![
        egui::pos2(c.x, c.y - r),
        egui::pos2(c.x + r, c.y),
        egui::pos2(c.x, c.y + r),
        egui::pos2(c.x - r, c.y),
    ];
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        color,
        Stroke::new(1.0, Color32::from_black_alpha(160)),
    ));
}
