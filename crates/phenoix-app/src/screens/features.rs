//! features screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_modules(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "Phoinex tools", "Feature library", "Each tool has its own workspace. Only implemented functionality is presented as available.");
        ui.label(
            RichText::new("The registry and JSON configuration schemas are embedded. Every row shows the actual runtime status; written specifications are not presented as finished features.")
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(14.0);

        let features = [
            (
                "frame_pacer",
                "Frame Pacer",
                "Advisory settings only; no Roblox client cap or ETW telemetry.",
                "Planned",
            ),
            (
                "asset_pack_manager",
                "Phoinex Asset Packs",
                "Hash-checked data-only theme archive import.",
                "Basic import",
            ),
            (
                "fflag_catalog",
                "FFlag Catalogue",
                "Compare user-selected JSON snapshots; read-only.",
                "Basic viewer",
            ),
            (
                "audio_bus",
                "Audio Bus",
                "Reads and sets the official Roblox Player Core Audio session volume.",
                "Implemented",
            ),
            (
                "screenshot_effects",
                "Screenshot Effects",
                "Non-destructive image presets written to new PNG files.",
                "Basic",
            ),
            (
                "presence_sanitiser",
                "Activity Sanitiser",
                "Local Discord Rich Presence with privacy filtering; server links never emitted.",
                "Source implemented",
            ),
            (
                "screenshot_vault",
                "Screenshot Vault",
                "Index and open images in a user-selected folder.",
                "Basic gallery",
            ),
            (
                "network_helper",
                "Network Helper",
                "TCP checks against three fixed Roblox HTTPS endpoints.",
                "Implemented",
            ),
            (
                "crash_forensics",
                "Crash Forensics",
                "Opt-in, redacted diagnostics ZIP export.",
                "Basic",
            ),
            (
                "ram_manager",
                "RAM Parker",
                "Optional reversible below-normal priority for the official Roblox Player.",
                "Basic",
            ),
            (
                "modpack_profiles",
                "Modpack Profiles",
                "Hash-checked JSON-only profile archive import.",
                "Basic import",
            ),
        ];

        for (index, (id, name, description, state)) in features.into_iter().enumerate() {
            egui::Frame::new()
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:02}", index + 1))
                                .monospace()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).strong());
                            ui.label(
                                RichText::new(description)
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let color = if state == "Implemented"
                                || state == "Basic"
                                || state == "Basic gallery"
                                || state == "Basic viewer"
                                || state == "Basic import"
                            {
                                Color32::from_rgb(133, 176, 137)
                            } else {
                                Color32::from_rgb(246, 179, 69)
                            };
                            ui.label(RichText::new(state).small().color(color));
                            if secondary_button(ui, "Open") {
                                match id {
                                    "screenshot_vault" => self.section = Section::Screenshots,
                                    "crash_forensics" => self.section = Section::Diagnostics,
                                    _ => self.active_feature = Some(id.to_owned()),
                                }
        if selected_feature == "asset_pack_manager" || selected_feature == "modpack_profiles" {
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }

        let Some(selected_feature) = self.active_feature.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            if secondary_button(ui, "← All features") {
                self.active_feature = None;
                return;
            }
        });
        let selected_title = match selected_feature.as_str() {
            "frame_pacer" => "Frame Pacer",
            "asset_pack_manager" => "Phoinex Asset Packs",
            "fflag_catalog" => "FFlag Catalogue",
            "audio_bus" => "Audio Bus",
            "screenshot_effects" => "Screenshot Effects",
            "presence_sanitiser" => "Activity Sanitiser",
            "network_helper" => "Network Helper",
            "ram_manager" => "RAM Parker",
            "modpack_profiles" => "Modpack Profiles",
            _ => "Feature details",
        };
        page_header(ui, "Feature workspace", selected_title, "Configure this tool without leaving the feature workspace.");
        if selected_feature == "frame_pacer" {
            empty_panel(ui, "Not implemented", "Frame Pacer is currently specification-only. No frame limit or Roblox client modification is available.");
            return;
        }
        ui.add_space(12.0);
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
                egui::ComboBox::from_label("Pack type")
                    .selected_text(self.pack_kind.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.pack_kind, phenoix_mods::packs::PackKind::Theme, "Phoinex theme assets");
                        ui.selectable_value(&mut self.pack_kind, phenoix_mods::packs::PackKind::Profile, "Modpack profile data");
                    });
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
        }
                                    ),
        if selected_feature == "screenshot_effects" {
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
        }
            });
        if selected_feature == "fflag_catalog" {

        ui.add_space(10.0);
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

        ui.add_space(10.0);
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
        }
                        .color(Color32::from_rgb(169, 151, 132)),
        if selected_feature == "network_helper" {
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
        ui.add_space(10.0);
        if selected_feature == "audio_bus" {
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

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("AUDIO BUS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Read and adjust the official Roblox Player's active Windows audio session. The system master volume and other applications are never changed.")
        }
                        .small()
        if selected_feature == "ram_manager" {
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

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
        }
        if selected_feature == "presence_sanitiser" {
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
        }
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
