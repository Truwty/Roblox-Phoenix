//! search screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_local_search(&mut self, ui: &mut egui::Ui, query: &str) {
        ui.label(RichText::new("Local search").size(22.0).strong());
        ui.label(RichText::new("Results are limited to your saved Phoinex data and built-in pages. Roblox catalogue, chat and global player searches are not queried.").small().color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(12.0);

        let accounts = self.profiles();
        let games = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let mut found = false;

        for profile in accounts {
            let haystack = format!(
                "{} {} {}",
                profile.display_name, profile.username, profile.user_id
            )
            .to_ascii_lowercase();
            if haystack.contains(query) {
                found = true;
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 20, 18))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&profile.display_name).strong());
                                ui.label(
                                    RichText::new(format!(
                                        "@{} · {}",
                                        profile.username, profile.user_id
                                    ))
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Open Accounts").clicked() {
                                    self.section = Section::Accounts;
                                    self.search_query.clear();
                                }
                            });
                        });
                    });
            }
        }

        for game in games {
            let haystack = format!("{} {}", game.name, game.place_id).to_ascii_lowercase();
            if haystack.contains(query) {
                found = true;
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 20, 18))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game.name).strong());
                                ui.label(
                                    RichText::new(format!("Public place ID · {}", game.place_id))
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, "Launch") {
                                    self.launch_saved_profile(game.id);
                                    self.search_query.clear();
                                }
                                if ui.button("Open Games").clicked() {
                                    self.section = Section::Profiles;
                                    self.search_query.clear();
                                }
                            });
                        });
                    });
            }
        }

        for (section, label) in [
            (Section::Home, "Launchpad"),
            (Section::Profiles, "Games"),
            (Section::Accounts, "Accounts"),
            (Section::Communities, "Communities"),
            (Section::Marketplace, "Marketplace"),
            (Section::Chat, "Chat"),
            (Section::Monitor, "Process monitor"),
            (Section::Modules, "Feature library"),
            (Section::Configuration, "Feature configuration"),
            (Section::Screenshots, "Screenshot Vault"),
            (Section::Diagnostics, "Diagnostics"),
            (Section::Settings, "Settings"),
        ] {
            if label.to_ascii_lowercase().contains(query) {
                found = true;
                if ui.button(format!("Open {label}")).clicked() {
                    self.section = section;
                    self.search_query.clear();
                }
            }
        }

        if !found {
            empty_panel(
                ui,
                "No local matches",
                "Try a saved account label, saved experience name, place ID or Phoinex tool name.",
            );
        }
    }

}
