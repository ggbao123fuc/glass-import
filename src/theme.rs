//! Shared black + white visual language.
//!
//! Constant names are semantic slots (`ACCENT` = secondary ink, `ACCENT_BRIGHT`
//! = emphasis) so components stay palette-agnostic; values are pure grayscale.

use eframe::egui::{self, Color32, FontId, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(10, 10, 10);
pub const BG_PANEL: Color32 = Color32::from_rgb(15, 15, 15);
pub const BG_TAB: Color32 = Color32::from_rgb(12, 12, 12);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(36, 36, 36);
pub const BG_HOVER: Color32 = Color32::from_rgb(23, 23, 23);
pub const LINE: Color32 = Color32::from_rgb(38, 38, 38);
pub const ACCENT: Color32 = Color32::from_rgb(162, 162, 162);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(112, 112, 112);
pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(246, 246, 246);
pub const TEXT: Color32 = Color32::from_rgb(232, 232, 232);
pub const DIM: Color32 = Color32::from_rgb(150, 150, 150);
pub const FAINT: Color32 = Color32::from_rgb(96, 96, 96);
pub const CODE_BG: Color32 = Color32::from_rgb(19, 19, 19);

/// Center a readable column and return whatever the inner closure returns.
pub fn content_column<R>(
    ui: &mut egui::Ui,
    max_width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let avail = ui.available_width();
    let side = ((avail - max_width) * 0.5).max(20.0);
    let width = (avail - side * 2.0).max(80.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(side);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            add_contents(ui)
        })
        .inner
    })
    .inner
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG_PANEL;
    v.extreme_bg_color = BG_TAB;
    v.faint_bg_color = BG_HOVER;
    v.hyperlink_color = ACCENT_BRIGHT;
    v.selection.bg_fill = Color32::from_rgb(72, 72, 72);
    v.selection.stroke = Stroke::new(1.0, ACCENT_BRIGHT);
    v.code.bg_color = CODE_BG;
    v.code.text_color = Some(ACCENT_BRIGHT);
    v.code.stroke = Stroke::new(1.0, LINE);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.bg_fill = BG_TAB;
    w.inactive.weak_bg_fill = BG_TAB;
    w.inactive.bg_stroke = Stroke::new(0.0, Color32::TRANSPARENT);
    w.inactive.fg_stroke = Stroke::new(1.0, DIM);
    w.hovered.bg_fill = BG_HOVER;
    w.hovered.weak_bg_fill = BG_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.active.bg_fill = BG_ACTIVE;
    w.active.weak_bg_fill = BG_ACTIVE;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, ACCENT_BRIGHT);
    w.open.bg_fill = BG_ACTIVE;
    w.open.weak_bg_fill = BG_ACTIVE;
    w.open.fg_stroke = Stroke::new(1.0, TEXT);

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(14.0));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(22.0));
    ctx.all_styles_mut(|s| *s = style.clone());
}
