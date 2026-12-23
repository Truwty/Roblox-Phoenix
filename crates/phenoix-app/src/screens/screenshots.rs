//! screenshots screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_screenshots(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Screenshot Vault").size(24.0).strong());
        ui.label(
            RichText::new("Browse image files in the folder you selected. Phoinex does not scan Roblox installation folders or read image contents during indexing.")
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(14.0);
        ui.label(
            RichText::new(self.screenshot_dir.clone())
                .monospace()
                .small(),
        );
        ui.horizontal(|ui| {
            if primary_button(ui, "Scan selected folder") {
                self.refresh_screenshots();
            }
            if ui.button("Open folder").clicked() {
                self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
            }
        });
        if let Some(error) = &self.screenshot_scan_error {
            ui.add_space(8.0);
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        ui.add_space(12.0);
        if self.screenshot_entries.is_empty() && self.screenshot_scan_error.is_none() {
            empty_panel(
                ui,
                "No scan results yet",
                "Choose a screenshot folder in Settings and scan it to list PNG, JPG, WEBP, BMP and GIF files.",
            );
        }
        for entry in self.screenshot_entries.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.name).strong());
                            if ui.button("Use for effects").clicked() {
                                self.effect_source_path = entry.path.to_string_lossy().into_owned();
                                self.section = Section::Modules;
                            }
                            if ui.button("Preview").clicked() {
                                self.preview_screenshot(ui.ctx(), &entry.path);
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · modified {} · {}",
                                format_bytes(entry.size_bytes),
                                entry.modified_unix,
                                entry.path.display()
                            ))
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Show").clicked() {
                                self.show_screenshot_file(&entry.path);
                            }
                        });
                    });
                });
            ui.add_space(5.0);
        }
        if let Some(error) = &self.screenshot_preview_error {
            ui.add_space(8.0);
            ui.colored_label(Color32::LIGHT_RED, error);
        }

        let mut close_preview = false;
        if let Some((path, texture)) = &self.screenshot_preview {
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "PREVIEW · {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close_preview = ui.button("Close preview").clicked();
                        });
                    });
                    ui.add_space(8.0);
                    ui.image((texture.id(), texture.size_vec2()));
                });
        }
        if close_preview {
            self.screenshot_preview = None;
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new("Read-only recursive index, depth capped at 5 and 500 files. Previews are loaded only when requested, limited to 32 MiB per source file and 4096 × 4096 pixels, then downscaled. Watch mode is not implemented.")
                .small()
                .color(Color32::from_rgb(169, 151, 132)),
        );
    }

}
