//! launchpad screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_home(&mut self, ui: &mut egui::Ui) {
        let active = self.active_profile();
        let saved_games = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let local_profiles = self.profiles();
        let linked_count = local_profiles
            .iter()
            .filter(|profile| matches!(&profile.auth_state, AuthState::Linked { .. }))
            .count();
        let profile_count = linked_count.to_string();
        let game_count = saved_games.len().to_string();
        let hero_logo = self.brand_texture.clone();
        let discovery_context = ui.ctx().clone();
        self.start_catalog_discovery(discovery_context.clone(), false);
        self.load_cached_catalog_images(&discovery_context);
        self.start_saved_place_images(
            saved_games.iter().map(|game| game.place_id).collect(),
            ui.ctx().clone(),
        );

        let content_height = ui.available_height();
        let available_width = ui.available_width();
        let show_sidebar = available_width >= 1_040.0;
        let right_width = if show_sidebar {
            (available_width * 0.30).clamp(270.0, 320.0)
        } else {
            0.0
        };
        let left_width = if show_sidebar {
            (available_width - right_width - 16.0).max(360.0)
        } else {
            available_width
        };

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_width, content_height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    main.set_width(left_width);
                    main.label(
                        RichText::new("WELCOME BACK")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    let welcome_name = active
                        .as_ref()
                        .map(|profile| profile.display_name.as_str())
                        .unwrap_or("Player");
                    main.label(
                        RichText::new(format!("{welcome_name}. Ready when you are."))
                            .size(25.0)
                            .strong()
                            .color(Color32::from_rgb(248, 241, 229)),
                    );
                    main.label(
                        RichText::new("Your Roblox setup, library and desktop tools — together.")
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    main.add_space(14.0);

                    egui::Frame::new()
                        .fill(Color32::from_rgb(34, 19, 13))
                        .stroke(Stroke::new(1.2, Color32::from_rgb(146, 78, 34)))
                        .corner_radius(egui::CornerRadius::same(16))
                        .inner_margin(egui::Margin::same(20))
                        .show(main, |hero| {
                            hero.horizontal(|hero| {
                                hero.vertical(|copy| {
                                    copy.label(
                                        RichText::new("PHOINEX / LAUNCHPAD")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(255, 184, 74)),
                                    );
                                    copy.add_space(7.0);
                                    copy.label(
                                        RichText::new("Make every session\nfeel like yours.")
                                            .size(30.0)
                                            .strong()
                                            .color(Color32::from_rgb(255, 244, 226)),
                                    );
                                    copy.add_space(6.0);
                                    copy.label(
                                        RichText::new("A cleaner home for your Roblox games.")
                                            .color(Color32::from_rgb(211, 183, 151)),
                                    );
                                    copy.add_space(14.0);
                                    copy.horizontal_wrapped(|actions| {
                                        if primary_button(actions, "Launch Roblox") {
                                            self.launch_client();
                                        }
                                        if actions.button("Browse games").clicked() {
                                            self.section = Section::Profiles;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                            self.selected_game_id = None;
                                        }
                                        if actions.button(if linked_count == 0 {
                                            "Connect Roblox"
                                        } else {
                                            "Manage accounts"
                                        }).clicked() {
                                            self.section = Section::Accounts;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                        }
                                    });
                                });
                                hero.with_layout(
                                    egui::Layout::right_to_left(Align::Center),
                                    |art| {
                                        if let Some(texture) = &hero_logo {
                                            art.add(
                                                egui::Image::new((
                                                    texture.id(),
                                                    egui::vec2(112.0, 112.0),
                                                ))
                                                .tint(Color32::from_rgb(255, 195, 108)),
                                            );
                                        } else {
                                            art.label(
                                                RichText::new("✦")
                                                    .size(84.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(255, 184, 74)),
                                            );
                                        }
                                    },
                                );
                            });
                        });

                    main.add_space(14.0);
                    main.horizontal_wrapped(|stats| {
                        metric_card(
                            stats,
                            "LINKED ACCOUNTS",
                            &profile_count,
                            "Verified with Roblox",
                        );
                        metric_card(
                            stats,
                            "YOUR GAMES",
                            &game_count,
                            "Saved public experiences",
                        );
                        metric_card(stats, "BUILT-IN TOOLS", "11", "Phoinex modules");
                    });

                    let discovery_games = self
                        .catalog_sorts
                        .first()
                        .map(|sort| sort.games.clone())
                        .unwrap_or_default();
                    let discovery_images = self.catalog_images.clone();
                    main.add_space(20.0);
                    main.horizontal(|heading| {
                        heading.label(
                            RichText::new("TRENDING EXPERIENCES")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        heading.with_layout(
                            egui::Layout::right_to_left(Align::Center),
                            |heading| {
                                if heading.link("Open full catalogue").clicked() {
                                    self.section = Section::Profiles;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                }
                            },
                        );
                    });
                    if discovery_games.is_empty() {
                        main.horizontal(|loading| {
                            if self.catalog_loading {
                                loading.add(egui::Spinner::new());
                                loading.label(
                                    RichText::new("Loading live Roblox Discover games…")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            } else if let Some(error) = &self.catalog_error {
                                loading.colored_label(Color32::LIGHT_RED, error);
                            } else {
                                loading.label(
                                    RichText::new("No live games were returned yet.")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            }
                        });
                    } else {
                        let available = main.available_width();
                        let columns = responsive_columns(available, 210.0, 12.0, 3);
                        let card_width = responsive_card_width(available, columns, 12.0);
                        main.horizontal_wrapped(|cards| {
                            for game in discovery_games.iter().take(6) {
                                let image = discovery_images.get(&game.universe_id);
                                egui::Frame::new()
                                    .fill(phenoix_ui::theme::SURFACE)
                                    .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                                    .corner_radius(egui::CornerRadius::same(11))
                                    .inner_margin(egui::Margin::same(10))
                                    .show(cards, |card| {
                                        let inner_width = (card_width - 20.0).max(160.0);
                                        card.set_min_width(inner_width);
                                        card.set_max_width(inner_width);
                                        card.set_min_height(214.0);
                                        card.vertical(|content| {
                                            let artwork_size = egui::vec2(inner_width, inner_width * 9.0 / 16.0);
                                            if let Some(texture) = image {
                                                content.add(
                                                    egui::Image::new((texture.id(), artwork_size))
                                                        .fit_to_exact_size(artwork_size),
                                                );
                                            } else {
                                                let (rect, _) = content.allocate_exact_size(artwork_size, egui::Sense::hover());
                                                content.painter().rect_filled(
                                                    rect,
                                                    egui::CornerRadius::same(7),
                                                    phenoix_ui::theme::SURFACE_RAISED,
                                                );
                                            }
                                            content.add_space(7.0);
                                            content.label(
                                                RichText::new(&game.name)
                                                    .strong()
                                                    .color(phenoix_ui::theme::TEXT),
                                            );
                                            status_badge(
                                                content,
                                                &format!("{} playing", game.player_count),
                                                phenoix_ui::theme::GOLD,
                                            );
                                            content.horizontal_wrapped(|actions| {
                                                if primary_button(actions, "Play") {
                                                    self.place_id = game.root_place_id.to_string();
                                                    self.launch_place();
                                                }
                                                if secondary_button(actions, "Save") {
                                                    self.save_catalog_game(game);
                                                }
                                            });
                                        });
                                    });
                            }
                        });
                    }

                    main.add_space(20.0);
                    main.horizontal(|heading| {
                        heading.label(
                            RichText::new("YOUR GAMES")
                                .size(18.0)
                                .strong()
                                .color(Color32::from_rgb(248, 241, 229)),
                        );
                        heading.with_layout(
                            egui::Layout::right_to_left(Align::Center),
                            |heading| {
                                if heading.link("View library").clicked() {
                                    self.section = Section::Profiles;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                    self.selected_game_id = None;
                                }
                            },
                        );
                    });
                    main.label(
                        RichText::new("Pick up where you left off.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    main.add_space(9.0);

                    if saved_games.is_empty() {
                        empty_panel(
                            main,
                            "Your library is waiting",
                            "Save a public Roblox place ID in Games and your shortcuts will appear here.",
                        );
                        main.add_space(8.0);
                        if primary_button(main, "Add your first game") {
                            self.section = Section::Profiles;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                            self.selected_game_id = None;
                        }
                    } else {
                        let available = main.available_width();
                        let columns = responsive_columns(available, 214.0, 12.0, 3);
                        let card_width = responsive_card_width(available, columns, 12.0);
                        main.horizontal_wrapped(|cards| {
                            for game in saved_games.iter().take(6) {
                                let saved_icon = self.saved_game_images.get(&game.place_id).cloned();
                                egui::Frame::new()
                                    .fill(phenoix_ui::theme::SURFACE)
                                    .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                                    .corner_radius(egui::CornerRadius::same(11))
                                    .inner_margin(egui::Margin::same(10))
                                    .show(cards, |card| {
                                        let inner_width = (card_width - 20.0).max(160.0);
                                        card.set_min_width(inner_width);
                                        card.set_max_width(inner_width);
                                        card.set_min_height(216.0);
                                        card.vertical(|content| {
                                            let artwork_size = egui::vec2(inner_width, inner_width * 9.0 / 16.0);
                                            if let Some(texture) = saved_icon {
                                                content.add(
                                                    egui::Image::new((texture.id(), artwork_size))
                                                        .fit_to_exact_size(artwork_size),
                                                );
                                            } else {
                                                let (rect, _) = content.allocate_exact_size(artwork_size, egui::Sense::hover());
                                                content.painter().rect_filled(
                                                    rect,
                                                    egui::CornerRadius::same(7),
                                                    phenoix_ui::theme::SURFACE_RAISED,
                                                );
                                                content.painter().text(
                                                    rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "Artwork unavailable",
                                                    egui::FontId::proportional(11.0),
                                                    phenoix_ui::theme::MUTED,
                                                );
                                            }
                                            content.add_space(7.0);
                                            content.label(
                                                RichText::new(&game.name)
                                                    .strong()
                                                    .color(phenoix_ui::theme::TEXT),
                                            );
                                            content.label(
                                                RichText::new(format!("PLACE {}", game.place_id))
                                                    .small()
                                                    .monospace()
                                                    .color(phenoix_ui::theme::MUTED),
                                            );
                                            content.label(
                                                RichText::new(if game.last_launched_at_unix > 0 {
                                                    "Played before"
                                                } else {
                                                    "Saved · not launched yet"
                                                })
                                                .small()
                                                .color(phenoix_ui::theme::GOLD),
                                            );
                                            content.horizontal_wrapped(|actions| {
                                                if primary_button(actions, "Play") {
                                                    self.launch_saved_profile(game.id);
                                                }
                                                if secondary_button(actions, "Details") {
                                                    self.selected_game_id = Some(game.id);
                                                    self.section = Section::Profiles;
                                                    self.active_feature = None;
                                                    self.submitted_search = None;
                                                }
                                            });
                                        });
                                    });
                            }
                        });
                    }
                },
            );

            if show_sidebar {
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(
                egui::vec2(right_width, content_height),
                egui::Layout::top_down(Align::Min),
                |side| {
                    side.set_min_width(right_width);

                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("YOUR PROFILE")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            panel.add_space(8.0);
                            if let Some(profile) = &active {
                                panel.label(
                                    RichText::new(&profile.display_name)
                                        .size(19.0)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new(format!("@{}", profile.username))
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                panel.label(
                                    RichText::new(format!("Roblox ID · {}", profile.user_id))
                                        .small()
                                        .monospace()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                let (account_state, account_color) =
                                    if matches!(&profile.auth_state, AuthState::Linked { .. }) {
                                        ("● LINKED WITH ROBLOX", Color32::from_rgb(137, 184, 128))
                                    } else {
                                        ("○ LOCAL PROFILE ONLY", Color32::from_rgb(169, 151, 132))
                                    };
                                panel.label(
                                    RichText::new(account_state)
                                        .small()
                                        .strong()
                                        .color(account_color),
                                );
                            } else {
                                panel.label(
                                    RichText::new("Connect your Roblox account")
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new("Link your identity securely using Roblox's official sign-in.")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            }
                            panel.add_space(10.0);
                            if panel.button("Manage accounts").clicked() {
                                self.section = Section::Accounts;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                            }
                        });

                    side.add_space(12.0);

                    #[cfg(windows)]
                    let client_state: (&str, &str) = if self.monitor_rows.is_empty() {
                        ("NOT DETECTED", "Open Roblox to see live process telemetry.")
                    } else {
                        ("RUNNING", "Official Roblox Player process detected.")
                    };
                    #[cfg(not(windows))]
                    let client_state: (&str, &str) = (
                        "WINDOWS BUILD",
                        "Live process monitoring is available on Windows x64.",
                    );

                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("ROBLOX CLIENT")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            panel.add_space(8.0);
                            panel.horizontal(|row| {
                                let state_color = if client_state.0 == "RUNNING" {
                                    Color32::from_rgb(246, 179, 69)
                                } else {
                                    Color32::from_rgb(203, 75, 49)
                                };
                                row.label(
                                    RichText::new("●")
                                        .size(13.0)
                                        .color(state_color),
                                );
                                row.label(
                                    RichText::new(client_state.0)
                                        .strong()
                                        .color(state_color),
                                );
                            });
                            panel.label(
                                RichText::new(client_state.1)
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
                            );
                            panel.add_space(7.0);
                            if panel.button("Open process monitor").clicked() {
                                self.section = Section::Monitor;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                            }
                        });

                    side.add_space(12.0);

                    if let Some(featured) = saved_games.first() {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(31, 20, 15))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(112, 58, 27)))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(14.0)
                            .show(side, |panel| {
                                panel.label(
                                    RichText::new("FEATURED FROM YOUR LIBRARY")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(255, 184, 74)),
                                );
                                panel.add_space(8.0);
                                panel.label(
                                    RichText::new(&featured.name)
                                        .size(17.0)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new(format!("Public place · {}", featured.place_id))
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                panel.add_space(8.0);
                                if primary_button(panel, "Launch featured game") {
                                    self.launch_saved_profile(featured.id);
                                }
                                if panel.small_button("View details").clicked() {
                                    self.selected_game_id = Some(featured.id);
                                    self.section = Section::Profiles;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                }
                            });
                    } else {
                        info_tile(
                            side,
                            "YOUR LIBRARY",
                            "Save public experiences to create your own launch collection.",
                        );
                    }

                    side.add_space(12.0);
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("QUICK ACCESS")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            for (section, label) in [
                                (Section::Profiles, "Games library"),
                                (Section::Accounts, "Roblox accounts"),
                                (Section::Modules, "Feature library"),
                                (Section::Screenshots, "Screenshot Vault"),
                            ] {
                                if panel.button(label).clicked() {
                                    self.section = section;
                                    self.selected_game_id = None;
                                    self.active_feature = None;
                                    self.submitted_search = None;
                                }
                            }
                        });
                },
                );
            } else {
                ui.add_space(12.0);
                ui.horizontal_wrapped(|compact| {
                    status_badge(
                        compact,
                        if linked_count > 0 {
                            "ROBLOX ACCOUNT LINKED"
                        } else {
                            "ACCOUNT NOT LINKED"
                        },
                        if linked_count > 0 {
                            phenoix_ui::theme::SUCCESS
                        } else {
                            phenoix_ui::theme::GOLD
                        },
                    );
                    status_badge(
                        compact,
                        if self.monitor_rows.is_empty() {
                            "PLAYER NOT DETECTED"
                        } else {
                            "PLAYER RUNNING"
                        },
                        if self.monitor_rows.is_empty() {
                            phenoix_ui::theme::MUTED
                        } else {
                            phenoix_ui::theme::SUCCESS
                        },
                    );
                    if secondary_button(compact, "Manage accounts") {
                        self.section = Section::Accounts;
                        self.active_feature = None;
                        self.submitted_search = None;
                    }
                    if secondary_button(compact, "Process monitor") {
                        self.section = Section::Monitor;
                        self.active_feature = None;
                        self.submitted_search = None;
                    }
                    if secondary_button(compact, "Feature library") {
                        self.section = Section::Modules;
                        self.active_feature = None;
                        self.submitted_search = None;
                    }
                });
            }
        });
    }
}
