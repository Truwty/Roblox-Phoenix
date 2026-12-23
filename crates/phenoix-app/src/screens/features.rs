//! Feature Library and dedicated tool workspaces.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_modules(&mut self, ui: &mut egui::Ui) {
        if let Some(feature_id) = self.active_feature.clone() {
            self.render_feature_workspace(ui, &feature_id);
            return;
        }
        self.render_feature_library(ui);
    }
    fn render_feature_library(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Phoinex tools",
            "Feature library",
            "Choose a tool to open its dedicated workspace. Availability labels reflect the actual implementation.",
        );
        let features = [
            (
                "frame_pacer",
                "Frame Pacer",
                "Advisory settings only; no Roblox client cap or ETW telemetry.",
                "Planned",
                false,
            ),
            (
                "asset_pack_manager",
                "Phoinex Asset Packs",
                "Verify and manage non-executable theme and profile archives.",
                "Basic import",
                true,
            ),
            (
                "fflag_catalog",
                "FFlag Catalogue",
                "Compare JSON snapshots you explicitly select. Read-only.",
                "Basic viewer",
                true,
            ),
            (
                "audio_bus",
                "Audio Bus",
                "Manage the official Roblox Player audio session.",
                "Implemented",
                true,
            ),
            (
                "screenshot_effects",
                "Screenshot Effects",
                "Create processed copies without overwriting source images.",
                "Basic",
                true,
            ),
            (
                "presence_sanitiser",
                "Activity Sanitiser",
                "Optional Discord Rich Presence through local IPC.",
                "Source implemented",
                true,
            ),
            (
                "screenshot_vault",
                "Screenshot Vault",
                "Browse images inside a folder you choose.",
                "Basic gallery",
                true,
            ),
            (
                "network_helper",
                "Network Helper",
                "Test connectivity to fixed public Roblox HTTPS endpoints.",
                "Implemented",
                true,
            ),
            (
                "crash_forensics",
                "Crash Forensics",
                "Create an opt-in redacted diagnostic bundle.",
                "Basic",
                true,
            ),
            (
                "ram_manager",
                "RAM Parker",
                "Temporarily lower the verified Player process priority.",
                "Basic",
                true,
            ),
            (
                "modpack_profiles",
                "Modpack Profiles",
                "Import and restore validated JSON-only profile archives.",
                "Basic import",
                true,
            ),
        ];
        let available_width = ui.available_width();
        let columns = responsive_columns(available_width, 248.0, 12.0, 3);
        let card_width = responsive_card_width(available_width, columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            for (id, name, description, availability, implemented) in features {
                egui::Frame::new()
                    .fill(phenoix_ui::theme::SURFACE)
                    .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(14))
                    .show(cards, |card| {
                        let inner_width = (card_width - 28.0).max(180.0);
                        card.set_min_width(inner_width);
                        card.set_max_width(inner_width);
                        card.set_min_height(170.0);
                        card.vertical(|content| {
                            let icon = match id {
                                "frame_pacer" | "ram_manager" => "monitor",
                                "asset_pack_manager" | "modpack_profiles" => "library",
                                "fflag_catalog" | "network_helper" => "diagnostics",
                                "audio_bus" => "settings",
                                "screenshot_effects" | "screenshot_vault" => "screenshots",
                                _ => "configuration",
                            };
                            let (icon_rect, _) = content.allocate_exact_size(
                                egui::vec2(32.0, 32.0),
                                egui::Sense::hover(),
                            );
                            paint_icon(
                                content.painter(),
                                icon,
                                icon_rect.center(),
                                24.0,
                                phenoix_ui::theme::GOLD,
                            );
                            content.add_space(5.0);
                            content.label(
                                RichText::new(name)
                                    .strong()
                                    .size(16.0)
                                    .color(phenoix_ui::theme::TEXT),
                            );
                            content.label(
                                RichText::new(description)
                                    .small()
                                    .color(phenoix_ui::theme::MUTED),
                            );
                            content.add_space(8.0);
                            content.horizontal_wrapped(|actions| {
                                status_badge(
                                    actions,
                                    availability,
                                    if implemented {
                                        phenoix_ui::theme::SUCCESS
                                    } else {
                                        phenoix_ui::theme::GOLD
                                    },
                                );
                                if secondary_button(actions, "Open workspace") {
                                    match id {
                                        "screenshot_vault" => self.section = Section::Screenshots,
                                        "crash_forensics" => self.section = Section::Diagnostics,
                                        _ => self.active_feature = Some(id.to_owned()),
                                    }
                                }
                            });
                        });
                    });
            }
        });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 16, 14))
            .stroke(Stroke::new(1.0, Color32::from_rgb(49, 37, 28)))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |note| {
                note.label(RichText::new("IMPLEMENTATION STATUS MATTERS").small().strong().color(phenoix_ui::theme::GOLD));
                note.label(RichText::new("Specification-only features are clearly marked. Importable archives are data-only and are never executed as code.").small().color(phenoix_ui::theme::MUTED));
            });
    }
    fn render_feature_workspace(&mut self, ui: &mut egui::Ui, id: &str) {
        if secondary_button(ui, "← Back to feature library") {
            self.active_feature = None;
            return;
        }
        let (title, description) = match id {
            "frame_pacer" => (
                "Frame Pacer",
                "This feature is specification-only; no frame cap is applied to the Roblox client.",
            ),
            "asset_pack_manager" => (
                "Phoinex Asset Packs",
                "Verify data-only archives, install supported assets and restore saved versions.",
            ),
            "fflag_catalog" => (
                "FFlag Catalogue",
                "Compare two JSON snapshots that you select. Phoinex does not modify Roblox configuration.",
            ),
            "audio_bus" => (
                "Audio Bus",
                "Read and adjust the official Roblox Player audio session without changing system volume.",
            ),
            "screenshot_effects" => (
                "Screenshot Effects",
                "Create a new image copy using a selected effect preset.",
            ),
            "presence_sanitiser" => (
                "Activity Sanitiser",
                "Control optional Discord Rich Presence using local desktop IPC.",
            ),
            "network_helper" => (
                "Network Helper",
                "Test reachability to fixed public Roblox HTTPS endpoints. This is not game-server ping.",
            ),
            "ram_manager" => (
                "RAM Parker",
                "Temporarily adjust the verified Roblox Player process priority. This is reversible.",
            ),
            "modpack_profiles" => (
                "Modpack Profiles",
                "Import and restore validated JSON-only profile data.",
            ),
            _ => (
                "Feature workspace",
                "This feature is not available in this build.",
            ),
        };
        page_header(ui, "Feature workspace", title, description);
        match id {
            "asset_pack_manager" => {
                self.pack_kind = phenoix_mods::packs::PackKind::Theme;
                self.render_asset_packs(ui, true);
            }
            "modpack_profiles" => {
                self.pack_kind = phenoix_mods::packs::PackKind::Profile;
                self.render_asset_packs(ui, false);
            }
            "fflag_catalog" => self.render_fflag_catalogue(ui),
            "audio_bus" => self.render_audio_bus(ui),
            "screenshot_effects" => self.render_screenshot_effects(ui),
            "presence_sanitiser" => self.render_activity_sanitiser(ui),
            "network_helper" => self.render_network_helper(ui),
            "ram_manager" => self.render_ram_parker(ui),
            "frame_pacer" => empty_panel(
                ui,
                "Not implemented",
                "No frame-rate cap or Roblox client modification is available.",
            ),
            _ => empty_panel(
                ui,
                "Feature unavailable",
                "This feature does not have a dedicated workspace in this build.",
            ),
        }
    }
    fn render_asset_packs(&mut self, ui: &mut egui::Ui, allow_kind_selection: bool) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("PHOINEX DATA PACKS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Import themes or profile data from a .phenoixpack ZIP. Archives are unsigned; SHA-256 checks integrity only, not publisher identity. Files are never executed.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add(TextEdit::singleline(&mut self.pack_archive_path).hint_text("Full path to .phenoixpack archive"));
                if allow_kind_selection {
                    egui::ComboBox::from_label("Pack type")
                        .selected_text(self.pack_kind.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.pack_kind,
                                phenoix_mods::packs::PackKind::Theme,
                                "Phoinex theme assets",
                            );
                            ui.selectable_value(
                                &mut self.pack_kind,
                                phenoix_mods::packs::PackKind::Profile,
                                "Modpack profile data",
                            );
                        });
                } else {
                    ui.label(
                        RichText::new(format!("PACK TYPE · {}", self.pack_kind.label()))
                            .small()
                            .strong()
                            .color(phenoix_ui::theme::GOLD),
                    );
                }
                if primary_button(ui, "Verify and install data pack") {
                    self.install_data_pack();
                }
                if let Some(error) = &self.pack_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                ui.add_space(12.0);
                ui.label(
                    RichText::new("SAVED PREVIOUS VERSIONS")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                if let Some(error) = &self.pack_backup_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                } else if self.pack_backups.is_empty() {
                    ui.label(
                        RichText::new("No previous pack versions are currently saved.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                } else {
                    let selected_text = self
                        .selected_pack_backup
                        .and_then(|index| self.pack_backups.get(index))
                        .map(|backup| {
                            format!(
                                "{} v{} · {}",
                                backup.manifest.name,
                                backup.manifest.version,
                                backup.manifest.kind.label()
                            )
                        })
                        .unwrap_or_else(|| "Select a previous version".to_owned());
                    egui::ComboBox::from_id_salt("saved-pack-backups")
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            for (index, backup) in self.pack_backups.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.selected_pack_backup,
                                    Some(index),
                                    format!(
                                        "{} v{} · {}",
                                        backup.manifest.name,
                                        backup.manifest.version,
                                        backup.manifest.kind.label()
                                    ),
                                );
                            }
                        });
                    if self.selected_pack_backup.is_some()
                        && primary_button(ui, "Restore selected saved version")
                    {
                        self.restore_selected_pack_backup();
                    }
                }

                if let Some(installed) = &self.pack_import {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "Installed · {} v{} · {} file(s)",
                            installed.manifest.name,
                            installed.manifest.version,
                            installed.manifest.files.len()
                        ))
                        .strong()
                        .color(Color32::from_rgb(133, 176, 137)),
                    );
                    ui.label(RichText::new(installed.path.display().to_string()).small().monospace());
                    if let Some(backup) = &installed.backup_path {
                        ui.label(
                            RichText::new(format!("Previous version backed up at {}", backup.display()))
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    }
                }
            });
    }

    fn render_screenshot_effects(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("SCREENSHOT EFFECTS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Apply a preset to a user-selected image. The source file is never overwritten.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add(TextEdit::singleline(&mut self.effect_source_path).hint_text("Full path to image file"));
                egui::ComboBox::from_label("Effect preset")
                    .selected_text(self.effect_preset.label())
                    .show_ui(ui, |ui| {
                        for preset in phenoix_mods::screenshot_effects::ScreenshotEffect::ALL {
                            ui.selectable_value(&mut self.effect_preset, preset, preset.label());
                        }
                    });
                if primary_button(ui, "Create effect copy") {
                    self.create_screenshot_effect_copy();
                }
                if let Some(error) = &self.effect_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(path) = &self.effect_output {
                    ui.label(RichText::new(format!("Saved: {}", path.display())).small().color(Color32::from_rgb(133, 176, 137)));
                }
            });
    }

    fn render_fflag_catalogue(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("READ-ONLY FFLAG CATALOGUE").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Compare two JSON snapshots you choose. Phoinex does not search for or write Roblox configuration.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add_space(8.0);
                ui.label("Baseline JSON path");
                ui.add(TextEdit::singleline(&mut self.fflag_baseline_path).hint_text("Path to first JSON snapshot"));
                ui.label("Comparison JSON path");
                ui.add(TextEdit::singleline(&mut self.fflag_compare_path).hint_text("Path to second JSON snapshot"));
                if primary_button(ui, "Compare snapshots") {
                    self.compare_fflag_snapshots();
                }
                if let Some(error) = &self.fflag_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(diff) = &self.fflag_diff {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!(
                        "{} differences{}",
                        diff.total_changes,
                        if diff.truncated { " · showing first 500" } else { "" }
                    )).strong());
                    for change in &diff.changes {
                        let (label, color) = match change.kind {
                            phenoix_mods::fflag::ChangeKind::Added => ("ADDED", Color32::from_rgb(133, 176, 137)),
                            phenoix_mods::fflag::ChangeKind::Removed => ("REMOVED", Color32::LIGHT_RED),
                            phenoix_mods::fflag::ChangeKind::Changed => ("CHANGED", Color32::from_rgb(246, 179, 69)),
                        };
                        let before = change.before.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        let after = change.after.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        ui.label(RichText::new(format!("{label}  {}", change.key)).strong().color(color));
                        ui.label(RichText::new(format!("{before}  →  {after}")).monospace().small().color(Color32::from_rgb(169, 151, 132)));
                    }
                }
            });
    }

    fn render_network_helper(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("NETWORK HELPER").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(RichText::new("Tests TCP connectivity to three fixed public Roblox HTTPS endpoints. No port scanning or host discovery.").small().color(Color32::from_rgb(169, 151, 132)));
                ui.add_space(8.0);
                if self.network_receiver.is_some() {
                    ui.label(RichText::new("Checking DNS and TCP connectivity…").small().color(Color32::from_rgb(169, 151, 132)));
                } else if primary_button(ui, "Test Roblox endpoints") {
                    self.start_network_probe(ui.ctx().clone());
                }
                if let Some(results) = &self.network_results {
                    ui.add_space(8.0);
                    for result in results {
                        let (label, color) = match result.status {
                            phenoix_mods::network::ProbeStatus::Connected => ("CONNECTED", Color32::from_rgb(133, 176, 137)),
                            phenoix_mods::network::ProbeStatus::DnsFailed => ("DNS FAILED", Color32::LIGHT_RED),
                            phenoix_mods::network::ProbeStatus::Unreachable => ("UNREACHABLE", Color32::LIGHT_RED),
                        };
                        let latency = result.elapsed.map(|value| format!("{} ms", value.as_millis())).unwrap_or_else(|| "—".to_owned());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}:{}", result.host, result.port)).monospace().small());
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{label} · {latency}")).small().color(color));
                            });
                        });
                    }
                }
            });
    }

    fn render_audio_bus(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("AUDIO BUS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Read and adjust the official Roblox Player's active Windows audio session. The system master volume and other applications are never changed.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                #[cfg(windows)]
                {
                    ui.horizontal(|ui| {
                        ui.label(format!("Roblox volume · {:.0}%", self.audio_volume_percent));
                        ui.add(
                            egui::Slider::new(&mut self.audio_volume_percent, 0.0..=100.0)
                                .step_by(1.0)
                                .show_value(false),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Read current volume").clicked() {
                            self.read_roblox_audio_volume();
                        }
                        if primary_button(ui, "Apply to Roblox") {
                            self.apply_roblox_audio_volume();
                        }
                        if ui.button("Open Windows mixer").clicked() {
                            self.open_audio_settings();
                        }
                    });
                    if let Some(error) = &self.audio_error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                }
                #[cfg(not(windows))]
                if primary_button(ui, "Open Windows app volume settings") {
                    self.open_audio_settings();
                }
            });
    }

    fn render_ram_parker(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("RAM PARKER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new(
                        "Optional: lower the exact Roblox Player process to Windows below-normal priority. This can reduce game responsiveness. No process memory, game files, threads or client settings are changed. Phoinex restores the previous priority on normal close; forced termination may require a manual reset in Task Manager.",
                    )
                    .small()
                    .color(Color32::from_rgb(169, 151, 132)),
                );
                #[cfg(windows)]
                {
                    if self.priority_session.is_some() {
                        if primary_button(ui, "Restore original Roblox priority") {
                            self.restore_roblox_priority();
                        }
                    } else if primary_button(ui, "Lower priority for this session") {
                        self.lower_roblox_priority();
                    }
                }
                #[cfg(not(windows))]
                ui.label(
                    RichText::new("Available in Windows builds only.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
    }

    fn render_activity_sanitiser(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ACTIVITY SANITISER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new("Uses Discord's local desktop IPC. It never reads Discord credentials and never sends server or private-server links.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                #[cfg(windows)]
                {
                    ui.horizontal(|ui| {
                        ui.label("Discord Application ID");
                        ui.add_sized(
                            [260.0, 30.0],
                            TextEdit::singleline(&mut self.presence_app_id)
                                .hint_text("17–20 digits"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Activity label");
                        ui.add_sized(
                            [260.0, 30.0],
                            TextEdit::singleline(&mut self.presence_place_label)
                                .hint_text("Optional experience name"),
                        );
                    });
                    egui::ComboBox::from_id_salt("presence-privacy")
                        .selected_text(match self.presence_privacy.as_str() {
                            "full" => "Full (no links collected)",
                            "hide_place_id" => "Hide place ID",
                            "hidden" => "Hidden",
                            _ => "Hide server links",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.presence_privacy, "full".to_owned(), "Full (server links are never sent)");
                            ui.selectable_value(&mut self.presence_privacy, "hide_place_id".to_owned(), "Hide place ID");
                            ui.selectable_value(&mut self.presence_privacy, "hidden".to_owned(), "Hidden");
                        });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.presence_show_place_name, "Show place name");
                        ui.checkbox(&mut self.presence_show_place_id, "Show place ID");
                        ui.checkbox(&mut self.presence_show_username, "Show account username");
                    });
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Set Discord Presence") {
                            self.set_discord_presence();
                        }
                        if ui.button("Clear Presence").clicked() {
                            self.clear_discord_presence();
                        }
                    });
                    ui.label(
                        RichText::new(if self.presence_session.is_some() {
                            "CONNECTED · local Discord IPC"
                        } else {
                            "DISCONNECTED · no IPC session held"
                        })
                        .small()
                        .color(if self.presence_session.is_some() {
                            Color32::from_rgb(133, 176, 137)
                        } else {
                            Color32::from_rgb(169, 151, 132)
                        }),
                    );
                    if let Some(error) = &self.presence_error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                    ui.hyperlink_to("Create your Discord application ID", "https://discord.com/developers/applications");
                }
                #[cfg(not(windows))]
                ui.label(
                    RichText::new("Available in Windows builds only.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
    }
}
