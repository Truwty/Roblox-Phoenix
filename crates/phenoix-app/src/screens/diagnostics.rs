//! Diagnostics screen.
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_diagnostics(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Support and troubleshooting",
            "Diagnostics",
            "Create an opt-in, redacted support bundle. Review its contents before sharing it.",
        );

        let available_width = ui.available_width();
        let columns = responsive_columns(available_width, 300.0, 12.0, 2);
        let card_width = responsive_card_width(available_width, columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            surface_card(cards, |panel| {
                let inner_width = (card_width - 30.0).max(180.0);
                panel.set_min_width(inner_width);
                panel.set_max_width(inner_width);
                section_label(panel, "Included in the export");
                panel.add_space(8.0);
                for item in [
                    "Phoinex application version",
                    "Operating system and architecture",
                    "UTC timestamp",
                    "Local profile count",
                    "Whether a local profile is selected",
                ] {
                    panel.horizontal_wrapped(|row| {
                        status_badge(row, "INCLUDED", phenoix_ui::theme::SUCCESS);
                        row.label(RichText::new(item).small().color(phenoix_ui::theme::TEXT));
                    });
                }
            });
            cards.add_space(8.0);
            surface_card(cards, |panel| {
                let inner_width = (card_width - 30.0).max(180.0);
                panel.set_min_width(inner_width);
                panel.set_max_width(inner_width);
                section_label(panel, "Explicitly excluded");
                panel.add_space(8.0);
                for item in [
                    "Roblox passwords and cookies",
                    "OAuth access tokens and refresh tokens",
                    "Account names and numeric user IDs",
                    "Roblox process memory",
                    "Hardware identifiers",
                    "Your local data directory path",
                ] {
                    panel.horizontal_wrapped(|row| {
                        status_badge(row, "EXCLUDED", phenoix_ui::theme::MUTED);
                        row.label(RichText::new(item).small().color(phenoix_ui::theme::TEXT));
                    });
                }
            });
        });

        ui.add_space(12.0);
        surface_card(ui, |panel| {
            section_label(panel, "Create a diagnostic bundle");
            panel.label(
                RichText::new("The ZIP is written to Phoinex's local diagnostics folder. Nothing is uploaded or sent automatically.")
                    .small()
                    .color(phenoix_ui::theme::MUTED),
            );
            panel.add_space(10.0);
            if primary_button(panel, "Create diagnostics ZIP") {
                self.export_diagnostics();
            }

            if let Some(path) = self.last_export.clone() {
                panel.add_space(12.0);
                panel.horizontal(|row| {
                    status_badge(row, "EXPORT CREATED", phenoix_ui::theme::SUCCESS);
                    row.label(
                        RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                            .strong()
                            .color(phenoix_ui::theme::TEXT),
                    );
                });
                panel.label(
                    RichText::new(path.display().to_string())
                        .small()
                        .monospace()
                        .color(phenoix_ui::theme::MUTED),
                );
                if secondary_button(panel, "Open diagnostics folder") {
                    if let Some(parent) = path.parent().map(Path::to_path_buf) {
                        self.open_folder(&parent);
                    }
                }
            } else {
                panel.add_space(8.0);
                panel.label(
                    RichText::new("No diagnostic bundle has been created in this session.")
                        .small()
                        .color(phenoix_ui::theme::MUTED),
                );
            }
        });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(48, 25, 18))
            .stroke(Stroke::new(1.0, phenoix_ui::theme::ORANGE))
            .corner_radius(egui::CornerRadius::same(11))
            .inner_margin(egui::Margin::same(13))
            .show(ui, |warning| {
                warning.label(
                    RichText::new("REVIEW BEFORE SHARING")
                        .small()
                        .strong()
                        .color(phenoix_ui::theme::ORANGE),
                );
                warning.label(
                    RichText::new("The bundle is local until you choose to share it. Open the ZIP and verify its contents before attaching it to a support request.")
                        .small()
                        .color(phenoix_ui::theme::TEXT),
                );
            });
    }
}
