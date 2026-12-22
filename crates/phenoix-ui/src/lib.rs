#![forbid(unsafe_code)]

//! Safe egui presentation layer. Platform operations live in dedicated crates.

use egui::{Align, Color32, Context, FontFamily, Layout, RichText, Stroke, Vec2};

/// Render the current shell view. State and actions are supplied by the application layer.
pub fn render(ctx: &Context) {
    let bg = Color32::from_rgb(17, 17, 15);
    let panel = Color32::from_rgb(24, 24, 22);
    let border = Color32::from_rgb(52, 51, 47);
    let text = Color32::from_rgb(233, 231, 225);
    let muted = Color32::from_rgb(154, 151, 142);
    let copper = Color32::from_rgb(196, 124, 61);

    ctx.set_visuals(egui::Visuals::dark());
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(bg).inner_margin(16.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("PHENOIX").strong().size(17.0).color(text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("EARLY DEVELOPMENT").small().color(muted));
                });
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(16.0);

            ui.horizontal(|ui| {
                for item in ["Accounts", "Library", "Mods", "Profiles", "Diagnostics", "Settings"] {
                    let response = ui.add(
                        egui::Button::new(RichText::new(item).color(if item == "Library" { copper } else { text }))
                            .fill(panel)
                            .stroke(Stroke::new(1.0, border))
                            .corner_radius(egui::CornerRadius::same(4)),
                    );
                    if response.clicked() {
                        // Navigation is wired by the application state owner in the full shell.
                    }
                }
            });

            ui.add_space(24.0);
            ui.label(RichText::new("Official client. External tools. No client modification.")
                .color(text).size(20.0).strong());
            ui.add_space(8.0);
            ui.label(RichText::new("Phenoix manages profiles, Windows companions and your own media.")
                .color(muted));

            ui.add_space(18.0);
            egui::Frame::new()
                .fill(panel)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("LAUNCH STATUS").small().color(muted));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Not connected").strong().color(text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new("—").monospace().color(copper));
                        });
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("Sign in and launch through Roblox's official client.")
                        .color(muted));
                });

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("RSS  — MB").family(FontFamily::Monospace).color(muted));
                    ui.separator();
                    ui.label(RichText::new("ACCOUNT  NONE").family(FontFamily::Monospace).color(muted));
                    ui.separator();
                    ui.label(RichText::new("UPDATE  —").family(FontFamily::Monospace).color(muted));
                });
            });
        });

    ctx.request_repaint_after(std::time::Duration::from_secs(30));
    let _ = Vec2::ZERO;
}
