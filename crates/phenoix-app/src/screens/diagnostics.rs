//! diagnostics screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_diagnostics(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Diagnostics").size(24.0).strong());
        ui.label(RichText::new("Create a small, opt-in diagnostic bundle. Phoinex does not collect process memory, Roblox cookies, passwords or hardware IDs.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(22, 18, 16)).stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("REDACTED EXPORT").small().strong().color(Color32::from_rgb(246, 179, 69)));
            ui.add_space(6.0);
            ui.label("Includes application version, OS architecture, selected-profile count and timestamp.");
            ui.label(RichText::new("Review the archive before sharing it with anyone.").small().color(Color32::from_rgb(169, 151, 132)));
            ui.add_space(12.0);
            if primary_button(ui, "Create diagnostics ZIP") {
                self.export_diagnostics();
            }
            if let Some(path) = &self.last_export {
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Created: {}", path.display())).small().color(Color32::from_rgb(133, 176, 137)));
            }
        });
    }

}
