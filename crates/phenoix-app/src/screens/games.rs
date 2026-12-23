//! games screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_roblox_catalog(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Live Roblox catalogue",
            "Discover experiences",
            "Browse public Roblox Discover categories, search and save games to your library.",
        );
        let context = ui.ctx().clone();
        self.load_cached_catalog_images(&context);
        if !self.catalog_requested {
            self.start_catalog_discovery(context.clone(), false);
        }

        let saved_place_ids = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default()
            .into_iter()
            .map(|profile| profile.place_id)
            .collect::<Vec<_>>();
        self.start_saved_place_images(saved_place_ids, context.clone());

        egui::Frame::new()
            .fill(Color32::from_rgb(25, 18, 14))
            .stroke(Stroke::new(1.2, Color32::from_rgb(112, 58, 27)))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(16.0)
            .show(ui, |panel| {
                panel.label(
                    RichText::new("ROBLOX DISCOVER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(255, 184, 74)),
                );
                panel.add_space(5.0);
                panel.label(
                    RichText::new("Explore the real Roblox games catalogue.")
                        .size(23.0)
                        .strong()
                        .color(Color32::from_rgb(248, 241, 229)),
                );
                panel.label(
                    RichText::new("Live public categories, keyword search, player counts and game artwork from Roblox.")
                        .small()
                        .color(Color32::from_rgb(185, 163, 140)),
                );
                panel.add_space(12.0);

                let mut submit_search = false;
                let mut show_discover = false;
                let mut refresh = false;
                panel.horizontal_wrapped(|bar| {
                    bar.add_sized(
                        [330.0, 34.0],
                        TextEdit::singleline(&mut self.catalog_query)
                            .hint_text("Search Roblox games…"),
                    );
                    if primary_button(bar, "Search Roblox") {
                        submit_search = true;
                    }
                    if bar.button("Discover").clicked() {
                        show_discover = true;
                    }
                    if bar.button("Refresh catalogue").clicked() {
                        refresh = true;
                    }
                });

                if submit_search {
                    self.start_catalog_search(None, false, context.clone());
                }
                if show_discover {
                    self.catalog_error = None;
                    self.start_catalog_sort_content(
                        self.catalog_selected_sort,
                        None,
                        false,
                        context.clone(),
                    );
                }
                if refresh {
                    self.catalog_requested = false;
                    self.start_catalog_discovery(context.clone(), true);
                }

                if !self.catalog_is_search && !self.catalog_sorts.is_empty() {
                    panel.add_space(10.0);
                    panel.label(
                        RichText::new("DISCOVER CATEGORIES")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    let mut requested_sort = None;
                    panel.horizontal_wrapped(|tabs| {
                        for (index, sort) in self.catalog_sorts.iter().enumerate() {
                            let selected = index == self.catalog_selected_sort;
                            let button = egui::Button::new(
                                RichText::new(&sort.display_name)
                                    .strong()
                                    .color(if selected {
                                        Color32::from_rgb(255, 198, 105)
                                    } else {
                                        Color32::from_rgb(205, 185, 164)
                                    }),
                            )
                            .fill(if selected {
                                Color32::from_rgb(68, 39, 21)
                            } else {
                                Color32::from_rgb(31, 24, 20)
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if selected {
                                    Color32::from_rgb(207, 112, 43)
                                } else {
                                    Color32::from_rgb(64, 44, 31)
                                },
                            ))
                            .corner_radius(egui::CornerRadius::same(7));
                            if tabs.add(button).clicked() {
                                requested_sort = Some(index);
                            }
                        }
                    });
                    if let Some(index) = requested_sort {
                        self.start_catalog_sort_content(index, None, false, context.clone());
                    }
                } else if self.catalog_is_search {
                    panel.add_space(10.0);
                    panel.label(
                        RichText::new(format!("SEARCH RESULTS · {}", self.catalog_query.trim()))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                }

                if self.catalog_loading {
                    panel.add_space(10.0);
                    panel.horizontal(|loading| {
                        loading.add(egui::Spinner::new());
                        loading.label(
                            RichText::new("Loading live results from Roblox…")
                                .small()
                                .color(Color32::from_rgb(185, 163, 140)),
                        );
                    });
                }

                if let Some(error) = &self.catalog_error {
                    panel.add_space(9.0);
                    panel.colored_label(Color32::LIGHT_RED, error);
                }

                panel.add_space(12.0);
                panel.horizontal(|heading| {
                    heading.label(
                        RichText::new(format!("EXPERIENCES · {}", self.catalog_games.len()))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    if self.catalog_is_search {
                        heading.label(
                            RichText::new("Roblox search results")
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    } else if let Some(sort) = self.catalog_sorts.get(self.catalog_selected_sort) {
                        heading.label(
                            RichText::new(&sort.display_name)
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    }
                });
            });

        if self.catalog_games.is_empty() {
            if !self.catalog_loading && self.catalog_error.is_none() {
                ui.add_space(8.0);
                empty_panel(
                    ui,
                    "No catalogue results yet",
                    "Search for an experience or refresh Roblox Discover to load current categories.",
                );
            }
            return;
        }

        ui.add_space(10.0);
        let games = self.catalog_games.clone();
        ui.horizontal_wrapped(|cards| {
            for game in games {
                let image = self.catalog_images.get(&game.universe_id).cloned();
                egui::Frame::new()
                    .fill(Color32::from_rgb(23, 19, 17))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                    .corner_radius(egui::CornerRadius::same(11))
                    .inner_margin(11.0)
                    .show(cards, |card| {
                        card.set_min_width(270.0);
                        card.set_max_width(310.0);
                        card.set_min_height(184.0);
                        card.horizontal(|body| {
                            if let Some(texture) = image {
                                body.add(egui::Image::new((
                                    texture.id(),
                                    egui::vec2(104.0, 104.0),
                                )));
                            } else {
                                body.allocate_ui_with_layout(
                                    egui::vec2(104.0, 104.0),
                                    egui::Layout::top_down(Align::Center),
                                    |placeholder| {
                                        placeholder.label(
                                            RichText::new("ROBLOX")
                                                .small()
                                                .strong()
                                                .color(Color32::from_rgb(205, 146, 69)),
                                        );
                                        placeholder.label(
                                            RichText::new(if self.catalog_loading {
                                                "Artwork loading"
                                            } else {
                                                "Official artwork unavailable"
                                            })
                                            .small()
                                            .color(Color32::from_rgb(133, 116, 100)),
                                        );
                                    },
                                );
                            }

                            body.vertical(|details| {
                                details.set_min_width(150.0);
                                details.label(
                                    RichText::new(&game.name)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                if !game.creator_name.is_empty() {
                                    details.label(
                                        RichText::new(format!("by {}", game.creator_name))
                                            .small()
                                            .color(Color32::from_rgb(169, 151, 132)),
                                    );
                                }
                                details.label(
                                    RichText::new(format!("{} playing", game.player_count))
                                        .small()
                                        .color(Color32::from_rgb(246, 179, 69)),
                                );
                                if game.is_sponsored {
                                    details.label(
                                        RichText::new("SPONSORED")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(237, 111, 38)),
                                    );
                                }
                                details.add_space(5.0);
                                if primary_button(details, "Play") {
                                    self.place_id = game.root_place_id.to_string();
                                    self.launch_place();
                                }
                                if details.small_button("Save to library").clicked() {
                                    self.save_catalog_game(&game);
                                }
                            });
                        });
                        card.hyperlink_to(
                            "Open on Roblox",
                            format!("https://www.roblox.com/games/{}", game.root_place_id),
                        );
                    });
                cards.add_space(7.0);
            }
        });

        if let Some(token) = self.catalog_next_page.clone() {
            ui.add_space(8.0);
            if primary_button(
                ui,
                if self.catalog_is_search {
                    "Load more Roblox search results"
                } else {
                    "Load more from this category"
                },
            ) {
                if self.catalog_is_search {
                    self.start_catalog_search(Some(token), true, context.clone());
                } else {
                    self.start_catalog_sort_content(
                        self.catalog_selected_sort,
                        Some(token),
                        true,
                        context.clone(),
                    );
                }
            }
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new("Game details and artwork are supplied by Roblox. Phoinex opens the official Roblox experience page or launch flow.")
                .small()
                .color(Color32::from_rgb(133, 116, 100)),
        );
    }

    pub(crate) fn render_profiles(&mut self, ui: &mut egui::Ui) {
        let profiles = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let active_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile_id);

        if let Some(selected_id) = self.selected_game_id {
            if let Some(game) = profiles
                .iter()
                .find(|profile| profile.id == selected_id)
                .cloned()
            {
                if ui.button("← Back to library").clicked() {
                    self.selected_game_id = None;
                }
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(33, 19, 14))
                    .stroke(Stroke::new(1.2, Color32::from_rgb(146, 78, 34)))
                    .corner_radius(egui::CornerRadius::same(15))
                    .inner_margin(22.0)
                    .show(ui, |hero| {
                        hero.label(
                            RichText::new("GAME DETAILS / LOCAL SHORTCUT")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(255, 184, 74)),
                        );
                        hero.add_space(8.0);
                        hero.label(
                            RichText::new(&game.name)
                                .size(30.0)
                                .strong()
                                .color(Color32::from_rgb(248, 241, 229)),
                        );
                        hero.label(
                            RichText::new(format!("Public Roblox place ID · {}", game.place_id))
                                .color(Color32::from_rgb(205, 177, 146)),
                        );
                        hero.add_space(16.0);
                        hero.horizontal(|actions| {
                            if primary_button(actions, "Launch experience") {
                                self.launch_saved_profile(game.id);
                            }
                            if danger_button(actions, "Delete shortcut…") {
                                self.pending_game_removal = Some(game.id);
                            }
                        });
                        hero.hyperlink_to(
                            "Open the official Roblox game page",
                            format!("https://www.roblox.com/games/{}", game.place_id),
                        );
                    });

                ui.add_space(14.0);
                ui.horizontal(|stats| {
                    metric_card(stats, "SHORTCUT TYPE", "PUBLIC", "Place ID only");
                    metric_card(
                        stats,
                        "LAST LAUNCH",
                        if game.last_launched_at_unix > 0 {
                            "PLAYED"
                        } else {
                            "NOT YET"
                        },
                        if game.last_launched_at_unix > 0 {
                            "A successful launch is recorded"
                        } else {
                            "No successful launch recorded"
                        },
                    );
                    metric_card(
                        stats,
                        "LIBRARY STATUS",
                        if active_id == Some(game.id) {
                            "SELECTED"
                        } else {
                            "SAVED"
                        },
                        "Stored locally on this PC",
                    );
                });

                ui.add_space(12.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(22, 18, 16))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(15.0)
                    .show(ui, |details| {
                        details.label(
                            RichText::new("ABOUT THIS SHORTCUT")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        details.add_space(6.0);
                        details.label(
                            RichText::new("Phoinex stores the experience name and public numeric place ID you supplied. Roblox owns the game information, live player counts, servers and catalogue data.")
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        details.add_space(8.0);
                        details.label(
                            RichText::new(format!("Saved on this device · {}", game.created_at_unix))
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if details.button("Select as current game").clicked() {
                            self.activate_launch_profile(game.id);
                        }
                    });
                self.show_pending_game_removal(ui.ctx());
                return;
            } else {
                self.selected_game_id = None;
            }
        }

        ui.horizontal(|tabs| {
            let discover_selected = !self.games_library_view;
            let library_selected = self.games_library_view;
            if tabs
                .selectable_label(discover_selected, RichText::new("Discover").strong())
                .clicked()
            {
                self.games_library_view = false;
            }
            if tabs
                .selectable_label(library_selected, RichText::new("My Library").strong())
                .clicked()
            {
                self.games_library_view = true;
            }
        });
        ui.separator();
        if !self.games_library_view {
            self.render_roblox_catalog(ui);
            return;
        }
        ui.add_space(12.0);

        ui.horizontal(|heading| {
            heading.vertical(|copy| {
                copy.label(
                    RichText::new("Your games")
                        .size(26.0)
                        .strong()
                        .color(Color32::from_rgb(248, 241, 229)),
                );
                copy.label(
                    RichText::new("A personal library of public Roblox experiences.")
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
        });
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(16.0)
            .show(ui, |form| {
                form.label(
                    RichText::new("ADD AN EXPERIENCE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                form.add_space(8.0);
                form.horizontal(|form| {
                    form.vertical(|form| {
                        form.label("Display name");
                        form.add_sized(
                            [280.0, 36.0],
                            TextEdit::singleline(&mut self.launch_profile_name)
                                .hint_text("e.g. Favourite experience"),
                        );
                    });
                    form.vertical(|form| {
                        form.label("Public place ID");
                        form.add_sized(
                            [210.0, 36.0],
                            TextEdit::singleline(&mut self.launch_profile_place_id)
                                .hint_text("Numeric place ID"),
                        );
                    });
                    form.with_layout(egui::Layout::bottom_up(Align::Min), |form| {
                        if primary_button(form, "Add to library") {
                            self.add_launch_profile();
                        }
                    });
                });
                form.add_space(6.0);
                form.label(
                    RichText::new(
                        "Public place IDs only. Private-server access codes are not accepted.",
                    )
                    .small()
                    .color(Color32::from_rgb(169, 151, 132)),
                );
            });

        ui.add_space(18.0);
        ui.horizontal(|heading| {
            heading.label(
                RichText::new(format!("SAVED EXPERIENCES · {}", profiles.len()))
                    .small()
                    .strong()
                    .color(Color32::from_rgb(246, 179, 69)),
            );
            heading.with_layout(egui::Layout::right_to_left(Align::Center), |heading| {
                if heading.link("Clear selection").clicked() {
                    self.selected_game_id = None;
                }
            });
        });
        ui.add_space(9.0);

        if profiles.is_empty() {
            empty_panel(
                ui,
                "Nothing in your library yet",
                "Add a name and a public Roblox place ID above. Your shortcuts stay on this device.",
            );
        } else {
            ui.horizontal_wrapped(|cards| {
                for profile in profiles {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(23, 19, 17))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(11))
                        .inner_margin(12.0)
                        .show(cards, |card| {
                            card.set_min_width(218.0);
                            card.set_min_height(160.0);
                            let saved_icon = self.saved_game_images.get(&profile.place_id).cloned();
                            card.horizontal(|content| {
                                if let Some(texture) = saved_icon {
                                    content.add(egui::Image::new((
                                        texture.id(),
                                        egui::vec2(70.0, 70.0),
                                    )));
                                } else {
                                    content.allocate_ui_with_layout(
                                        egui::vec2(70.0, 70.0),
                                        egui::Layout::top_down(Align::Center),
                                        |placeholder| {
                                            placeholder.label(
                                                RichText::new("ROBLOX")
                                                    .small()
                                                    .strong()
                                                    .color(Color32::from_rgb(205, 146, 69)),
                                            );
                                            placeholder.label(
                                                RichText::new("Artwork unavailable")
                                                    .small()
                                                    .color(Color32::from_rgb(133, 116, 100)),
                                            );
                                        },
                                    );
                                }
                                content.vertical(|details| {
                                    details.set_min_width(115.0);
                                    details.label(
                                        RichText::new(&profile.name)
                                            .strong()
                                            .color(Color32::from_rgb(248, 241, 229)),
                                    );
                                    details.label(
                                        RichText::new(format!("PLACE {}", profile.place_id))
                                            .small()
                                            .monospace()
                                            .color(Color32::from_rgb(169, 151, 132)),
                                    );
                                    details.label(
                                        RichText::new(if active_id == Some(profile.id) {
                                            "CURRENTLY SELECTED"
                                        } else if profile.last_launched_at_unix > 0 {
                                            "PLAYED BEFORE"
                                        } else {
                                            "SAVED"
                                        })
                                        .small()
                                        .color(Color32::from_rgb(205, 146, 69)),
                                    );
                                });
                            });
                            card.add_space(5.0);
                            card.horizontal(|actions| {
                                if primary_button(actions, "Launch") {
                                    self.launch_saved_profile(profile.id);
                                }
                                if actions.small_button("Details").clicked() {
                                    self.selected_game_id = Some(profile.id);
                                }
                            });
                        });
                    cards.add_space(8.0);
                }
            });
        }

        self.show_pending_game_removal(ui.ctx());

        if let Some(error) = &self.launch_profile_error {
            ui.add_space(8.0);
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Library storage error: {error}"),
            );
        }
    }
    fn show_pending_game_removal(&mut self, context: &egui::Context) {
        let Some(game_id) = self.pending_game_removal else {
            return;
        };
        let mut confirm = false;
        let mut cancel = false;
        let mut open = true;
        egui::Window::new("Delete saved experience")
            .id(egui::Id::unique("delete-game-confirmation"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(context, |dialog| {
                dialog.label(
                    RichText::new("Remove this shortcut from your Phoinex library?")
                        .strong()
                        .color(phenoix_ui::theme::TEXT),
                );
                dialog.label(
                    RichText::new(
                        "This does not delete the Roblox experience or affect your Roblox account.",
                    )
                    .color(phenoix_ui::theme::MUTED),
                );
                dialog.add_space(12.0);
                dialog.horizontal(|actions| {
                    confirm = danger_button(actions, "Delete shortcut");
                    cancel = secondary_button(actions, "Keep it");
                });
            });
        if confirm {
            self.pending_game_removal = None;
            self.remove_launch_profile(game_id);
            self.selected_game_id = None;
        } else if cancel || !open {
            self.pending_game_removal = None;
        }
    }
}
