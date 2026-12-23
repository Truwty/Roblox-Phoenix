//! configuration screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_configuration(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Advanced settings",
            "Feature configuration",
            "Edit Phoinex-owned settings using Base → Account → Game inheritance. Nothing is written into Roblox files.",
        );
        ui.horizontal(|ui| {
            for (scope, label) in [
                (ConfigScope::Base, "BASE"),
                (ConfigScope::Account, "ACCOUNT"),
                (ConfigScope::Game, "GAME"),
            ] {
                status_badge(
                    ui,
                    label,
                    if self.config_scope == scope {
                        phenoix_ui::theme::GOLD
                    } else {
                        phenoix_ui::theme::MUTED
                    },
                );
            }
        });
        ui.add_space(12.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CONFIGURATION TARGET")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Feature ID");
                        ui.add_sized(
                            [220.0, 34.0],
                            TextEdit::singleline(&mut self.config_feature_id)
                                .hint_text("e.g. frame_pacer"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("Layer");
                        egui::ComboBox::from_id_salt("configuration-scope")
                            .selected_text(match self.config_scope {
                                ConfigScope::Base => "Base",
                                ConfigScope::Account => "Account",
                                ConfigScope::Game => "Game",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Base,
                                    "Base",
                                );
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Account,
                                    "Account",
                                );
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Game,
                                    "Game",
                                );
                            });
                    });
                });
                ui.add_space(6.0);
                let account = self
                    .active_profile()
                    .map(|profile| format!("{} (@{})", profile.display_name, profile.username))
                    .unwrap_or_else(|| "No selected account".to_owned());
                let game = self
                    .launch_profiles
                    .as_ref()
                    .and_then(LaunchProfileStore::active_profile)
                    .map(|profile| format!("{} · place {}", profile.name, profile.place_id))
                    .unwrap_or_else(|| "No selected experience".to_owned());
                ui.label(
                    RichText::new(format!("Account layer: {account}"))
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.label(
                    RichText::new(format!("Game layer: {game}"))
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("JSON OBJECT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add(
                    TextEdit::multiline(&mut self.config_json)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(9),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Load schema defaults").clicked() {
                        self.load_feature_defaults();
                    }
                    if ui.button("Load layer").clicked() {
                        self.load_feature_config();
                    }
                    if primary_button(ui, "Save layer") {
                        self.save_feature_config();
                    }
                    if ui.button("Preview resolved config").clicked() {
                        self.preview_feature_config();
                    }
                });
                if let Some(error) = &self.config_error {
                    ui.add_space(6.0);
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(preview) = &self.config_preview {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("RESOLVED: BASE → ACCOUNT → GAME")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(preview).monospace());
                        });
                }
            });

        ui.add_space(14.0);
        egui::Frame::new().fill(Color32::from_rgb(24,20,18)).stroke(Stroke::new(1.0,Color32::from_rgb(58,41,32))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui,|ui|{
            ui.label(RichText::new("FEATURE CONFIG SHARE CODE").small().strong().color(Color32::from_rgb(255,122,26)));
            ui.label(RichText::new("Share one feature's JSON settings. Codes contain no account IDs, profile names or Roblox credentials. Import only loads the data into this editor; Save layer still performs schema validation.").small().color(Color32::from_rgb(165,154,143)));
            ui.add_space(8.0);
            ui.add(TextEdit::multiline(&mut self.config_share_code).code_editor().desired_width(f32::INFINITY).desired_rows(3));
            ui.horizontal(|ui|{
                if primary_button(ui,"Generate share code"){self.generate_config_share_code();}
                if ui.button("Load share code into editor").clicked(){self.load_config_share_code();}
            });
        });

        if let Some(error) = &self.config_storage_error {
            ui.add_space(10.0);
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Configuration storage error: {error}"),
            );
        }
    }
}
