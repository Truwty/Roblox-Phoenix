//! Phoinex design tokens and global egui theme.
use egui::{Color32, Context, Stroke};
#[cfg(windows)]
use std::sync::{Arc, OnceLock};

pub const CANVAS: Color32 = Color32::from_rgb(9, 10, 13);
pub const SURFACE: Color32 = Color32::from_rgb(17, 19, 24);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(25, 28, 35);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(43, 36, 29);
pub const NAV_SELECTED: Color32 = Color32::from_rgb(53, 35, 21);
pub const BORDER: Color32 = Color32::from_rgb(48, 49, 55);
pub const GOLD: Color32 = Color32::from_rgb(246, 179, 69);
pub const ORANGE: Color32 = Color32::from_rgb(237, 111, 38);
pub const CRIMSON: Color32 = Color32::from_rgb(196, 56, 48);
pub const TEXT: Color32 = Color32::from_rgb(245, 246, 249);
pub const MUTED: Color32 = Color32::from_rgb(158, 165, 176);
pub const SUCCESS: Color32 = Color32::from_rgb(133, 176, 137);

/// Apply the shared dark gold/ember palette and stable desktop control sizing.
pub fn apply(ctx: &Context) {
    configure_windows_font_fallbacks(ctx);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.widgets.inactive.bg_fill = SURFACE_RAISED;
    visuals.widgets.inactive.fg_stroke.color = TEXT;
    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.fg_stroke.color = GOLD;
    visuals.widgets.active.bg_fill = NAV_SELECTED;
    visuals.widgets.active.fg_stroke.color = TEXT;
    visuals.widgets.open.bg_fill = SURFACE_HOVER;
    visuals.widgets.open.fg_stroke.color = GOLD;
    visuals.selection.bg_fill = NAV_SELECTED;
    visuals.selection.stroke = Stroke::new(1.0, GOLD);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);
    ctx.set_visuals(visuals);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = egui::vec2(12.0, 10.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.interact_size.y = 38.0;
        style.spacing.menu_margin = egui::Margin::same(9);
        style.spacing.window_margin = egui::Margin::same(14);
    });
}


/// Register common Windows text fonts after the egui defaults. The fallback
/// stack is used for Roblox experience names and creator labels that contain
/// characters outside the primary UI font. Navigation icons are vector-drawn
/// and are deliberately independent of this font stack.
#[cfg(windows)]
fn configure_windows_font_fallbacks(ctx: &Context) {
    static CONFIGURED: OnceLock<()> = OnceLock::new();
    CONFIGURED.get_or_init(|| {
        let mut fonts = egui::FontDefinitions::default();
        let candidates = [
            ("Windows Segoe UI", r"C:\Windows\Fonts\segoeui.ttf"),
            ("Windows Arial", r"C:\Windows\Fonts\arial.ttf"),
            ("Windows Malgun Gothic", r"C:\Windows\Fonts\malgun.ttf"),
            ("Windows Consolas", r"C:\Windows\Fonts\consola.ttf"),
        ];
        let mut proportional = Vec::new();
        let mut monospace = Vec::new();
        for (name, path) in candidates {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            fonts.font_data.insert(
                name.to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            if name == "Windows Consolas" {
                monospace.push(name.to_owned());
            } else {
                proportional.push(name.to_owned());
            }
        }
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.extend(proportional);
        }
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.extend(monospace);
        }
        ctx.set_fonts(fonts);
    });
}

#[cfg(not(windows))]
fn configure_windows_font_fallbacks(_ctx: &Context) {}
