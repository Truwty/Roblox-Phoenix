#![forbid(unsafe_code)]

//! Small, reusable Phoinex presentation primitives and display helpers.

use eframe::egui::{self, Color32, RichText, Stroke};

const SURFACE: Color32 = Color32::from_rgb(22, 17, 14);
const BORDER: Color32 = Color32::from_rgb(64, 43, 29);
const GOLD: Color32 = Color32::from_rgb(246, 181, 73);
const MUTED: Color32 = Color32::from_rgb(169, 151, 132);
const TEXT: Color32 = Color32::from_rgb(248, 241, 229);

pub fn format_duration(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let seconds = seconds % 60;
    if days > 0 {
        format!("{days}d {hours:02}h {minutes:02}m")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m {seconds:02}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

#[cfg(windows)]
pub fn sparkline(values: &[f32]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    values
        .iter()
        .map(|value| {
            let index = ((*value / 100.0).clamp(0.0, 1.0) * 7.0).round() as usize;
            BARS[index]
        })
        .collect()
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .strong()
                .color(Color32::from_rgb(24, 16, 10)),
        )
        .fill(GOLD)
        .stroke(Stroke::new(1.0, Color32::from_rgb(255, 205, 112)))
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(0.0, 36.0)),
    )
    .clicked()
}

pub fn metric_card(ui: &mut egui::Ui, title: &str, value: &str, caption: &str) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(15.0)
        .show(ui, |ui| {
            ui.set_min_width(150.0);
            ui.label(RichText::new(title).small().strong().color(GOLD));
            ui.label(RichText::new(value).size(26.0).strong().color(TEXT));
            ui.label(RichText::new(caption).small().color(MUTED));
        });
}

pub fn info_tile(ui: &mut egui::Ui, title: &str, caption: &str) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(13.0)
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().small().color(GOLD));
            ui.label(RichText::new(caption).small().color(MUTED));
        });
}

pub fn empty_panel(ui: &mut egui::Ui, title: &str, description: &str) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().color(TEXT));
            ui.label(RichText::new(description).small().color(MUTED));
        });
}
