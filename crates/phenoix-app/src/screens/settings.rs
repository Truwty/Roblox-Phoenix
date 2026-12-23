//! Settings screen.
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_settings(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Phoinex preferences",
            "Settings",
            "Manage local storage and application information. These settings affect Phoinex, not Roblox.",
        );

        let top_width = ui.available_width();
        let top_columns = responsive_columns(top_width, 300.0, 12.0, 2);
        let top_card_width = responsive_card_width(top_width, top_columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            surface_card(cards, |card| {
                let inner_width = (top_card_width - 30.0).max(180.0);
                card.set_min_width(inner_width);
                card.set_max_width(inner_width);
                section_label(card, "Application data");
                card.add_space(6.0);
                card.label(
                    RichText::new("Phoinex data directory")
                        .strong()
                        .color(phenoix_ui::theme::TEXT),
                );
                card.label(
                    RichText::new(self.data_dir.display().to_string())
                        .small()
                        .monospace()
                        .color(phenoix_ui::theme::MUTED),
                );
                card.add_space(10.0);
                if secondary_button(card, "Open data folder") {
                    self.open_folder(&self.data_dir.clone());
                }
                card.add_space(8.0);
                card.label(
                    RichText::new("Profiles, preferences and local configuration are stored on this PC.")
                        .small()
                        .color(phenoix_ui::theme::MUTED),
                );
            });
            cards.add_space(8.0);
            surface_card(cards, |card| {
                let inner_width = (top_card_width - 30.0).max(180.0);
                card.set_min_width(inner_width);
                card.set_max_width(inner_width);
                section_label(card, "Screenshot storage");
                card.add_space(6.0);
                card.label(
                    RichText::new("Selected screenshot folder")
                        .strong()
                        .color(phenoix_ui::theme::TEXT),
                );
                card.add(
                    TextEdit::singleline(&mut self.screenshot_dir)
                        .desired_width(f32::INFINITY)
                        .hint_text("Type or paste a folder path"),
                );
                card.add_space(8.0);
                card.horizontal_wrapped(|actions| {
                    if secondary_button(actions, "Open folder") {
                        self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
                    }
                    if primary_button(actions, "Save location") {
                        self.save_screenshot_directory();
                    }
                });
                card.add_space(8.0);
                card.label(
                    RichText::new("Only the folder you select is indexed. Phoinex does not scan the Roblox installation directory.")
                        .small()
                        .color(phenoix_ui::theme::MUTED),
                );
            });
        });

        ui.add_space(12.0);
        surface_card(ui, |card| {
            section_label(card, "About Phoinex");
            card.add_space(6.0);
            card.horizontal_wrapped(|row| {
                row.label(
                    RichText::new("ROBLOX PHOINEX")
                        .strong()
                        .size(17.0)
                        .color(phenoix_ui::theme::TEXT),
                );
                status_badge(
                    row,
                    &format!("VERSION {}", env!("CARGO_PKG_VERSION")),
                    phenoix_ui::theme::GOLD,
                );
                status_badge(row, "WINDOWS COMPANION", phenoix_ui::theme::MUTED);
            });
            card.label(
                RichText::new("An independent native Windows companion. Roblox account linking uses official OAuth; game launching remains with the official Roblox client.")
                    .small()
                    .color(phenoix_ui::theme::MUTED),
            );
            card.add_space(8.0);
            card.horizontal_wrapped(|links| {
                links.hyperlink_to(
                    "GitHub repository",
                    "https://github.com/Truwty/Roblox-Phoenix",
                );
                links.separator();
                links.hyperlink_to(
                    "Security policy",
                    "https://github.com/Truwty/Roblox-Phoenix/blob/main/SECURITY.md",
                );
                links.separator();
                links.hyperlink_to(
                    "MIT licence",
                    "https://github.com/Truwty/Roblox-Phoenix/blob/main/LICENSE",
                );
            });
        });

        ui.add_space(12.0);
        let cards_width = ui.available_width();
        let columns = responsive_columns(cards_width, 300.0, 12.0, 2);
        let card_width = responsive_card_width(cards_width, columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            surface_card(cards, |card| {
                let inner_width = (card_width - 30.0).max(180.0);
                card.set_min_width(inner_width);
                card.set_max_width(inner_width);
                section_label(card, "Security and privacy");
                card.add_space(8.0);
                for item in [
                    "Roblox identity linking uses official OAuth.",
                    "OAuth refresh tokens remain protected by Windows DPAPI.",
                    "Phoinex never asks for Roblox passwords or browser cookies.",
                    "Diagnostics are created locally only when requested.",
                    "Roblox process memory is neither read nor modified.",
                    "Roblox client files are not patched or rewritten.",
                ] {
                    card.horizontal(|row| {
                        row.label(
                            RichText::new("OK")
                                .strong()
                                .color(phenoix_ui::theme::SUCCESS),
                        );
                        row.label(RichText::new(item).small().color(phenoix_ui::theme::TEXT));
                    });
                }
            });
            cards.add_space(8.0);
            surface_card(cards, |card| {
                let inner_width = (card_width - 30.0).max(180.0);
                card.set_min_width(inner_width);
                card.set_max_width(inner_width);
                section_label(card, "Keyboard shortcuts");
                card.add_space(8.0);
                card.horizontal(|row| {
                    status_badge(row, "CTRL + K", phenoix_ui::theme::GOLD);
                    row.label(
                        RichText::new("Open the command palette")
                            .small()
                            .color(phenoix_ui::theme::TEXT),
                    );
                });
                card.horizontal(|row| {
                    status_badge(row, "ESC", phenoix_ui::theme::MUTED);
                    row.label(
                        RichText::new("Close the palette or quick actions")
                            .small()
                            .color(phenoix_ui::theme::TEXT),
                    );
                });
                card.add_space(8.0);
                if primary_button(card, "Open command palette") {
                    self.command_palette_open = true;
                    self.quick_actions_open = false;
                }
            });
        });

        ui.add_space(12.0);
        if let Some(error) = &self.storage_error {
            ui.add_space(10.0);
            egui::Frame::new()
                .fill(Color32::from_rgb(48, 20, 18))
                .stroke(Stroke::new(1.0, phenoix_ui::theme::CRIMSON))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(12.0)
                .show(ui, |panel| {
                    panel.label(
                        RichText::new("STORAGE NEEDS ATTENTION")
                            .small()
                            .strong()
                            .color(phenoix_ui::theme::CRIMSON),
                    );
                    panel.label(error);
                });
        }
    }
}
