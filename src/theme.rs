//! Shared black + purple visual language.

use eframe::egui::{self, Color32, FontId, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(11, 10, 15);
pub const BG_PANEL: Color32 = Color32::from_rgb(17, 15, 24);
pub const BG_TAB: Color32 = Color32::from_rgb(14, 13, 20);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(40, 29, 68);
pub const BG_HOVER: Color32 = Color32::from_rgb(27, 23, 39);
pub const LINE: Color32 = Color32::from_rgb(32, 27, 46);
pub const ACCENT: Color32 = Color32::from_rgb(167, 139, 250);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(124, 99, 200);
pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(211, 197, 255);
pub const TEXT: Color32 = Color32::from_rgb(232, 227, 242);
pub const DIM: Color32 = Color32::from_rgb(140, 131, 160);
pub const FAINT: Color32 = Color32::from_rgb(86, 79, 105);
pub const CODE_BG: Color32 = Color32::from_rgb(22, 19, 33);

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
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = Color32::from_rgb(62, 44, 106);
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
