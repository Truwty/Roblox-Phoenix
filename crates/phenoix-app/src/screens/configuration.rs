//! configuration screen rendering.
#![allow(clippy::too_many_lines)]
use std::collections::HashMap;
use std::sync::OnceLock;

use super::super::*;

fn embedded_schema(feature_id: &str) -> Option<&'static serde_json::Value> {
    static SCHEMAS: OnceLock<HashMap<&'static str, serde_json::Value>> = OnceLock::new();
    SCHEMAS
        .get_or_init(|| {
            phenoix_mods::schemas::embedded_schemas()
                .iter()
                .filter_map(|(id, bytes)| {
                    serde_json::from_slice::<serde_json::Value>(bytes)
                        .ok()
                        .map(|schema| (*id, schema))
                })
                .collect()
        })
        .get(feature_id)
}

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
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Feature");
                        let current_feature = self.config_feature_id.clone();
                        egui::ComboBox::from_id_salt("configuration-feature")
                            .selected_text(
                                phenoix_mods::built_in_features()
                                    .iter()
                                    .find(|feature| feature.id == self.config_feature_id.as_str())
                                    .map(|feature| feature.name)
                                    .unwrap_or("Select a feature"),
                            )
                            .show_ui(ui, |choices| {
                                for feature in phenoix_mods::built_in_features() {
                                    choices.selectable_value(
                                        &mut self.config_feature_id,
                                        feature.id.to_owned(),
                                        feature.name,
                                    );
                                }
                            });
                        if current_feature != self.config_feature_id {
                            self.load_feature_defaults();
                            self.config_error = None;
                            self.config_preview = None;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label("Configuration layer");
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

                let schema = embedded_schema(&self.config_feature_id);
                let mut visual_config = serde_json::from_str::<serde_json::Value>(&self.config_json)
                    .unwrap_or_else(|_| serde_json::Value::Object(serde_json::Map::new()));
                let original_visual_config = visual_config.clone();

                ui.collapsing("Visual settings", |visual| {
                    if let Some(schema) = schema {
                        visual.label(
                            RichText::new("SCHEMA-BACKED CONTROLS")
                                .small()
                                .strong()
                                .color(phenoix_ui::theme::GOLD),
                        );
                        visual.label(
                            RichText::new("Fixed safety values are locked. Changes are still checked by the embedded schema when you save.")
                                .small()
                                .color(phenoix_ui::theme::MUTED),
                        );
                        visual.add_space(8.0);
                        Self::render_schema_controls(visual, schema, &mut visual_config);
                    } else {
                        empty_panel(
                            visual,
                            "No visual schema available",
                            "Use the advanced JSON editor for this configuration.",
                        );
                    }
                });

                if visual_config != original_visual_config {
                    self.config_json = serde_json::to_string_pretty(&visual_config)
                        .unwrap_or_else(|_| "{}".to_owned());
                    self.config_error = None;
                    self.config_preview = None;
                }

                ui.collapsing("Advanced JSON editor", |advanced| {
                    advanced.label(
                        RichText::new("JSON OBJECT")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    advanced.add(
                        TextEdit::multiline(&mut self.config_json)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(9),
                    );
                });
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

    fn render_schema_controls(
        ui: &mut egui::Ui,
        schema: &serde_json::Value,
        config: &mut serde_json::Value,
    ) {
        let Some(properties) = schema
            .get("properties")
            .and_then(serde_json::Value::as_object)
        else {
            empty_panel(
                ui,
                "Schema has no editable properties",
                "Use the advanced JSON editor.",
            );
            return;
        };
        let Some(values) = config.as_object_mut() else {
            empty_panel(
                ui,
                "Configuration is not an object",
                "Load schema defaults before editing.",
            );
            return;
        };

        for (key, property) in properties {
            let Some(value) = values.get_mut(key) else {
                continue;
            };
            let label = key
                .split('_')
                .map(|part| {
                    let mut chars = part.chars();
                    chars
                        .next()
                        .map(|first| first.to_uppercase().to_string() + chars.as_str())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join(" ");
            let constant = property.get("const");
            let enumeration = property.get("enum").and_then(serde_json::Value::as_array);
            let type_name = property
                .get("type")
                .and_then(|kind| {
                    kind.as_str().or_else(|| {
                        kind.as_array()
                            .and_then(|items| items.iter().find_map(serde_json::Value::as_str))
                    })
                })
                .unwrap_or("unknown");

            surface_card(ui, |field| {
                field.horizontal_wrapped(|field| {
                    field.set_min_width(260.0);
                    field.vertical(|copy| {
                        copy.label(
                            RichText::new(&label)
                                .strong()
                                .color(phenoix_ui::theme::TEXT),
                        );
                        if let Some(description) = property
                            .get("description")
                            .and_then(serde_json::Value::as_str)
                        {
                            copy.label(
                                RichText::new(description)
                                    .small()
                                    .color(phenoix_ui::theme::MUTED),
                            );
                        }
                    });

                    if let Some(constant) = constant {
                        field.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |value_ui| {
                                status_badge(
                                    value_ui,
                                    &format!("LOCKED · {}", Self::schema_value_label(constant)),
                                    phenoix_ui::theme::SUCCESS,
                                );
                            },
                        );
                    } else if let Some(options) = enumeration {
                        egui::ComboBox::from_id_salt(("schema-enum", key))
                            .selected_text(Self::schema_value_label(value))
                            .show_ui(field, |choices| {
                                for option in options {
                                    choices.selectable_value(
                                        value,
                                        option.clone(),
                                        Self::schema_value_label(option),
                                    );
                                }
                            });
                    } else {
                        match type_name {
                            "boolean" => {
                                if let Some(current) = value.as_bool() {
                                    let mut edited = current;
                                    field.checkbox(&mut edited, "");
                                    if edited != current {
                                        *value = serde_json::Value::Bool(edited);
                                    }
                                }
                            }
                            "integer" => {
                                if let Some(current) = value.as_i64() {
                                    let minimum = property
                                        .get("minimum")
                                        .and_then(serde_json::Value::as_i64);
                                    let maximum = property
                                        .get("maximum")
                                        .and_then(serde_json::Value::as_i64);
                                    let mut edited = current;
                                    if let (Some(minimum), Some(maximum)) = (minimum, maximum) {
                                        if minimum < maximum {
                                            field.add(
                                                egui::Slider::new(&mut edited, minimum..=maximum)
                                                    .show_value(true),
                                            );
                                        } else {
                                            field.add(egui::DragValue::new(&mut edited));
                                        }
                                    } else {
                                        field.add(egui::DragValue::new(&mut edited));
                                    }
                                    if edited != current {
                                        *value = serde_json::Value::from(edited);
                                    }
                                }
                            }
                            "number" => {
                                if let Some(current) = value.as_f64() {
                                    let minimum = property
                                        .get("minimum")
                                        .and_then(serde_json::Value::as_f64);
                                    let maximum = property
                                        .get("maximum")
                                        .and_then(serde_json::Value::as_f64);
                                    let mut edited = current;
                                    if let (Some(minimum), Some(maximum)) = (minimum, maximum) {
                                        if minimum < maximum {
                                            field.add(
                                                egui::Slider::new(&mut edited, minimum..=maximum)
                                                    .show_value(true),
                                            );
                                        } else {
                                            field.add(egui::DragValue::new(&mut edited));
                                        }
                                    } else {
                                        field.add(egui::DragValue::new(&mut edited));
                                    }
                                    if (edited - current).abs() > f64::EPSILON {
                                        if let Some(number) = serde_json::Number::from_f64(edited) {
                                            *value = serde_json::Value::Number(number);
                                        }
                                    }
                                }
                            }
                            "string" => {
                                let mut edited = value.as_str().unwrap_or_default().to_owned();
                                field.add(
                                    TextEdit::singleline(&mut edited)
                                        .desired_width(210.0)
                                        .hint_text("Enter a value"),
                                );
                                if edited != value.as_str().unwrap_or_default() {
                                    *value = serde_json::Value::String(edited);
                                }
                            }
                            _ => {
                                field.label(
                                    RichText::new("Edit in Advanced JSON")
                                        .small()
                                        .color(phenoix_ui::theme::MUTED),
                                );
                            }
                        }
                    }
                });
            });
            ui.add_space(6.0);
        }
    }

    fn schema_value_label(value: &serde_json::Value) -> String {
        match value {
            serde_json::Value::String(value) => value.replace('_', " "),
            serde_json::Value::Null => "Not set".to_owned(),
            _ => value.to_string(),
        }
    }
}
