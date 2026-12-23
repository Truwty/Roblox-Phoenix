//! settings screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_settings(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings").size(24.0).strong());
        ui.label(
            RichText::new("Local storage and quick access.")
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(22, 18, 16)).stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("APPLICATION DATA").small().strong().color(Color32::from_rgb(246, 179, 69)));
            ui.label(RichText::new(self.data_dir.display().to_string()).monospace());
            ui.horizontal(|ui| {
                if ui.button("Open data folder").clicked() {
                    self.open_folder(&self.data_dir.clone());
                }
                if ui.button("Open screenshot folder").clicked() {
                    self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
                }
                if ui.button("Save screenshot location").clicked() {
                    self.save_screenshot_directory();
                }
            });
            ui.add_space(12.0);
            ui.label(RichText::new("SCREENSHOT LOCATION").small().strong().color(Color32::from_rgb(246, 179, 69)));
            ui.add_sized([520.0, 34.0], TextEdit::singleline(&mut self.screenshot_dir));
            ui.label(RichText::new("This folder is user-selected. Phoinex does not read the Roblox installation directory.").small().color(Color32::from_rgb(169, 151, 132)));
        });
        if let Some(error) = &self.storage_error {
            ui.add_space(10.0);
            ui.colored_label(Color32::LIGHT_RED, format!("Storage error: {error}"));
        }
    }
}
