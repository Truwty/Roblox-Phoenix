//! accounts screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_accounts(&mut self, ui: &mut egui::Ui) {
        let gold = Color32::from_rgb(246, 179, 69);
        let orange = Color32::from_rgb(237, 111, 38);
        let text = Color32::from_rgb(248, 241, 229);
        let muted = Color32::from_rgb(169, 151, 132);
        let surface = Color32::from_rgb(22, 17, 14);
        let border = phenoix_ui::theme::BORDER;
        let brand_texture = self.brand_texture.clone();

        page_header(
            ui,
            "Roblox identity",
            "Your accounts",
            "Link identities through Roblox's official sign-in and manage local Phoinex profiles.",
        );
        ui.horizontal(|ui| {
            if self.oauth_login_pending {
                ui.spinner();
                status_badge(ui, "WAITING FOR ROBLOX", gold);
            } else {
                status_badge(
                    ui,
                    "OFFICIAL OAUTH · PKCE",
                    Color32::from_rgb(133, 176, 137),
                );
            }
        });
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(phenoix_ui::theme::SURFACE_RAISED)
            .stroke(Stroke::new(1.2, phenoix_ui::theme::ORANGE))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(20))
            .show(ui, |hero| {
                hero.horizontal_wrapped(|hero| {
                    hero.vertical(|copy| {
                        copy.label(RichText::new("ROBLOX ACCOUNT LINKING").small().strong().color(gold));
                        copy.add_space(6.0);
                        copy.label(
                            RichText::new("Sign in with Roblox.")
                                .size(26.0)
                                .strong()
                                .color(text),
                        );
                        copy.label(
                            RichText::new("Authorise Phoinex through Roblox's own sign-in and consent screen.")
                                .color(Color32::from_rgb(211, 183, 151)),
                        );
                        copy.add_space(12.0);
                        copy.add_enabled_ui(
                            !self.oauth_login_pending
                                && roblox_oauth::validate_client_id(DEFAULT_ROBLOX_OAUTH_CLIENT_ID),
                            |actions| {
                            if primary_button(actions, "Continue with Roblox") {
                                self.start_roblox_login();
                            }
                        });
                        copy.add_space(5.0);
                        copy.label(
                            RichText::new("No password entry, browser-cookie access or .ROBLOSECURITY handling.")
                                .small()
                                .color(Color32::from_rgb(194, 166, 140)),
                        );
                    });
                    hero.with_layout(Layout::right_to_left(Align::Center), |art| {
                        let (rect, _) = art.allocate_exact_size(
                            egui::vec2(82.0, 82.0),
                            egui::Sense::hover(),
                        );
                        if let Some(texture) = &brand_texture {
                            art.painter().image(
                                texture.id(),
                                rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                Color32::WHITE,
                            );
                        } else {
                            paint_icon(
                                art.painter(),
                                "accounts",
                                rect.center(),
                                54.0,
                                phenoix_ui::theme::GOLD,
                            );
                        }
                    });
                });
            });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("LINKED ACCOUNTS")
                        .small()
                        .strong()
                        .color(gold),
                );
                ui.label(RichText::new("Saved on this PC").strong().color(text));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let linked_count = self
                    .profiles()
                    .iter()
                    .filter(|profile| matches!(&profile.auth_state, AuthState::Linked { .. }))
                    .count();
                ui.label(
                    RichText::new(format!("{linked_count} LINKED"))
                        .small()
                        .strong()
                        .color(gold),
                );
            });
        });
        ui.add_space(8.0);

        let profiles = self.profiles();
        self.start_account_headshots(
            profiles.iter().map(|profile| profile.user_id).collect(),
            ui.ctx().clone(),
        );
        let active_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        if profiles.is_empty() {
            empty_panel(
                ui,
                "No Roblox accounts linked",
                "Continue with Roblox above to add your first account. Your identity is verified through the official OAuth user-info endpoint.",
            );
        }

        for profile in profiles {
            let linked = matches!(&profile.auth_state, AuthState::Linked { .. });
            let avatar_texture = self
                .account_headshot_images
                .get(&profile.user_id)
                .map(egui::TextureHandle::id);
            egui::Frame::new()
                .fill(phenoix_ui::theme::SURFACE)
                .stroke(Stroke::new(
                    1.0,
                    if active_id == Some(profile.id) {
                        orange
                    } else {
                        border
                    },
                ))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(14.0)
                .show(ui, |card| {
                    card.horizontal_wrapped(|card| {
                        card.allocate_ui(egui::vec2(46.0, 46.0), |avatar| {
                            if let Some(texture) = avatar_texture {
                                avatar.add(
                                    egui::Image::new((texture, egui::vec2(46.0, 46.0)))
                                        .fit_to_exact_size(egui::vec2(46.0, 46.0)),
                                );
                            } else {
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(54, 32, 20))
                                    .stroke(Stroke::new(1.0, border))
                                    .corner_radius(egui::CornerRadius::same(23))
                                    .inner_margin(7.0)
                                    .show(avatar, |avatar| {
                                        avatar.centered_and_justified(|avatar| {
                                            avatar.label(
                                                RichText::new(
                                                    profile
                                                        .display_name
                                                        .chars()
                                                        .next()
                                                        .unwrap_or('R')
                                                        .to_uppercase()
                                                        .to_string(),
                                                )
                                                .size(21.0)
                                                .strong()
                                                .color(gold),
                                            );
                                        });
                                    });
                            }
                        });
                        card.vertical(|details| {
                            details.label(
                                RichText::new(&profile.display_name)
                                    .size(17.0)
                                    .strong()
                                    .color(text),
                            );
                            details.label(
                                RichText::new(format!(
                                    "@{}  ·  {}",
                                    profile.username, profile.user_id
                                ))
                                .small()
                                .monospace()
                                .color(muted),
                            );
                            details.horizontal_wrapped(|details| {
                                status_badge(
                                    details,
                                    if linked {
                                        "LINKED WITH ROBLOX"
                                    } else {
                                        "LOCAL PROFILE ONLY"
                                    },
                                    if linked {
                                        Color32::from_rgb(137, 184, 128)
                                    } else {
                                        muted
                                    },
                                );
                                if active_id == Some(profile.id) {
                                    status_badge(details, "ACTIVE IN PHOINEX", gold);
                                }
                            });
                        });
                        card.horizontal_wrapped(|actions| {
                            if linked
                                && !self.oauth_login_pending
                                && secondary_button(actions, "Refresh link")
                            {
                                self.refresh_roblox_link(profile.user_id);
                            }
                            if active_id != Some(profile.id) {
                                let response = actions.button("Set active");
                                if response
                                    .on_hover_text(
                                        "Changes the selected Phoinex profile only; it does not switch the Roblox Player login.",
                                    )
                                    .clicked()
                                {
                                    self.activate_account(profile.id);
                                }
                            }
                            if danger_button(actions, "Remove…") {
                                self.pending_account_removal = Some(profile.id);
                            }
                        });
                    });
                });
            ui.add_space(7.0);
        }

        if let Some(profile_id) = self.pending_account_removal {
            let mut confirm = false;
            let mut cancel = false;
            let mut open = true;
            egui::Window::new("Remove Phoinex account")
                .id(egui::Id::unique("remove-account-confirmation"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(390.0)
                .show(ui.ctx(), |dialog| {
                    dialog.label(RichText::new("This removes the profile from this PC.").strong().color(text));
                    dialog.label(RichText::new("Any OAuth refresh token stored for this profile will also be deleted. Your Roblox account itself is not affected.").color(muted));
                    dialog.add_space(12.0);
                    dialog.horizontal(|actions| {
                        confirm = danger_button(actions, "Remove account");
                        cancel = secondary_button(actions, "Keep account");
                    });
                });
            if confirm {
                self.pending_account_removal = None;
                self.remove_account(profile_id);
            } else if cancel || !open {
                self.pending_account_removal = None;
            }
        }

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(phenoix_ui::theme::SURFACE)
            .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(12.0)
            .show(ui, |note| {
                note.label(RichText::new("IMPORTANT DISTINCTION").small().strong().color(gold));
                note.label(
                    RichText::new("This links your Roblox identity to Phoinex. It does not sign the separate Roblox Player app in or switch the account currently used by that game client.")
                        .small()
                        .color(muted),
                );
            });

        ui.add_space(10.0);
        ui.collapsing("Add a local-only profile (manual)", |ui| {
            ui.label(
                RichText::new("Use this only for a label that you do not want to authenticate.")
                    .small()
                    .color(muted),
            );
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.label("Username");
                    ui.add_sized(
                        [190.0, 34.0],
                        TextEdit::singleline(&mut self.username).hint_text("Roblox username"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("Display name");
                    ui.add_sized(
                        [190.0, 34.0],
                        TextEdit::singleline(&mut self.display_name).hint_text("Display name"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("User ID");
                    ui.add_sized(
                        [150.0, 34.0],
                        TextEdit::singleline(&mut self.user_id).hint_text("Numeric ID"),
                    );
                });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if primary_button(ui, "Save local profile") {
                        self.add_account();
                    }
                });
            });
        });
    }
}
