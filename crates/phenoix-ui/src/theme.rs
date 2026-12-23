//! Phoinex design tokens and global egui theme.
use egui::{Color32, Context, Stroke};

pub const CANVAS: Color32 = Color32::from_rgb(10, 9, 9);
pub const SURFACE: Color32 = Color32::from_rgb(22, 18, 16);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(31, 24, 20);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(58, 35, 22);
pub const BORDER: Color32 = Color32::from_rgb(56, 39, 29);
pub const GOLD: Color32 = Color32::from_rgb(246, 179, 69);
pub const ORANGE: Color32 = Color32::from_rgb(237, 111, 38);
pub const CRIMSON: Color32 = Color32::from_rgb(196, 56, 39);
pub const TEXT: Color32 = Color32::from_rgb(248, 241, 229);
pub const MUTED: Color32 = Color32::from_rgb(169, 151, 132);
pub const SUCCESS: Color32 = Color32::from_rgb(133, 176, 137);

/// Apply the shared dark ember palette and comfortable control sizing.
pub fn apply(ctx: &Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.widgets.inactive.bg_fill = SURFACE_RAISED;
    visuals.widgets.inactive.fg_stroke.color = MUTED;
    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.fg_stroke.color = GOLD;
    visuals.widgets.active.bg_fill = Color32::from_rgb(93, 48, 25);
    visuals.widgets.active.fg_stroke.color = TEXT;
    visuals.widgets.open.bg_fill = SURFACE_HOVER;
    visuals.widgets.open.fg_stroke.color = GOLD;
    visuals.selection.bg_fill = Color32::from_rgb(112, 62, 26);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    ctx.set_visuals(visuals);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        style.spacing.button_padding = egui::vec2(13.0, 9.0);
        style.spacing.interact_size.y = 38.0;
        style.spacing.menu_margin = egui::Margin::same(8);
    });
}
