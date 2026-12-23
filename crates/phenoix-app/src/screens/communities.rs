//! communities screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_communities(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Support and community",
            "Community spaces",
            "Official Phoinex support destinations and your saved public community bookmarks. Links open externally.",
        );

        let support = [
            (
                "Discord support",
                "Announcements, help and community discussion.",
                "Join the Phoinex Discord",
                "https://discord.gg/Qbgcjfk5S7",
            ),
            (
                "Yapin support",
                "A second community and support destination.",
                "Open Phoinex on Yapin",
                "https://yapin.gg/invite/SNZR",
            ),
            (
                "Roblox Communities",
                "Browse and manage communities on Roblox itself.",
                "Open Roblox Communities",
                "https://www.roblox.com/communities",
            ),
        ];
        let support_width = ui.available_width();
        let support_columns = responsive_columns(support_width, 250.0, 12.0, 3);
        let support_card_width = responsive_card_width(support_width, support_columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            for (title, description, link, url) in support {
                surface_card(cards, |card| {
                    let inner_width = (support_card_width - 30.0).max(180.0);
                    card.set_min_width(inner_width);
                    card.set_max_width(inner_width);
                    card.set_min_height(150.0);
                    section_label(card, title);
                    card.add_space(5.0);
                    card.label(RichText::new(description).color(phenoix_ui::theme::TEXT));
                    card.add_space(8.0);
                    card.hyperlink_to(link, url);
                });
                cards.add_space(8.0);
            }
        });

        ui.add_space(12.0);
        surface_card(ui, |panel| {
            section_label(panel, "Your community bookmarks");
            panel.label(
                RichText::new(
                    "Save public Discord, Yapin or Roblox Communities links for quick access.",
                )
                .small()
                .color(phenoix_ui::theme::MUTED),
            );
            panel.add_space(10.0);
            panel.horizontal_wrapped(|form| {
                form.vertical(|field| {
                    field.label("Name");
                    field.add_sized(
                        [200.0, 36.0],
                        TextEdit::singleline(&mut self.community_bookmark_name)
                            .hint_text("Community name"),
                    );
                });
                form.vertical(|field| {
                    field.label("Public HTTPS URL");
                    field.add_sized(
                        [330.0, 36.0],
                        TextEdit::singleline(&mut self.community_bookmark_url)
                            .hint_text("https://discord.gg/..."),
                    );
                });
                form.with_layout(egui::Layout::bottom_up(Align::Min), |actions| {
                    if primary_button(actions, "Add bookmark") {
                        self.add_community_bookmark();
                    }
                });
            });

            panel.add_space(12.0);
            let items = self
                .community_bookmarks
                .as_ref()
                .map(CommunityBookmarkStore::list)
                .unwrap_or_default();
            if items.is_empty() {
                empty_panel(
                    panel,
                    "No bookmarks yet",
                    "Your saved public community links will appear here.",
                );
            } else {
                for item in items {
                    surface_card(panel, |bookmark| {
                        bookmark.horizontal_wrapped(|content| {
                            content.vertical(|details| {
                                details.label(
                                    RichText::new(&item.name)
                                        .strong()
                                        .color(phenoix_ui::theme::TEXT),
                                );
                                details.label(
                                    RichText::new(&item.url)
                                        .small()
                                        .color(phenoix_ui::theme::MUTED),
                                );
                            });
                            content.hyperlink_to("Open bookmark", &item.url);
                            if danger_button(content, "Remove…") {
                                self.pending_community_bookmark_removal = Some(item.id);
                            }
                        });
                    });
                    panel.add_space(6.0);
                }
            }
        });

        if let Some(error) = &self.community_bookmark_error {
            ui.add_space(8.0);
            status_badge(ui, "BOOKMARK NOT SAVED", phenoix_ui::theme::CRIMSON);
            ui.colored_label(Color32::LIGHT_RED, error);
        }

        if let Some(bookmark_id) = self.pending_community_bookmark_removal {
            let mut confirm = false;
            let mut cancel = false;
            let mut open = true;
            egui::Window::new("Remove community bookmark")
                .id(egui::Id::unique("remove-community-bookmark-confirmation"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(370.0)
                .show(ui.ctx(), |dialog| {
                    dialog.label(
                        RichText::new("Remove this saved link from Phoinex?")
                            .strong()
                            .color(phenoix_ui::theme::TEXT),
                    );
                    dialog.label(
                        RichText::new("This only removes the local bookmark. It does not affect the external community or invite.")
                            .small()
                            .color(phenoix_ui::theme::MUTED),
                    );
                    dialog.add_space(10.0);
                    dialog.horizontal(|actions| {
                        confirm = danger_button(actions, "Remove bookmark");
                        cancel = secondary_button(actions, "Keep bookmark");
                    });
                });
            if confirm {
                self.pending_community_bookmark_removal = None;
                self.remove_community_bookmark(bookmark_id);
            } else if cancel || !open {
                self.pending_community_bookmark_removal = None;
            }
        }
    }

    pub(crate) fn render_destinations(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Roblox on the web",
            "Destinations",
            "Open Roblox-owned services in your default browser. Phoinex does not mirror listings or handle messages.",
        );
        let destinations = [
            (
                "Avatar Marketplace",
                "Browse avatar items, accessories and avatar bundles.",
                "https://www.roblox.com/catalog",
            ),
            (
                "Creator Store",
                "Find creator assets and tools on Roblox.",
                "https://create.roblox.com/store",
            ),
            (
                "Roblox Messages",
                "Continue conversations on the official Roblox website.",
                "https://www.roblox.com/messages",
            ),
            (
                "Roblox Communities",
                "Browse and manage communities on Roblox.",
                "https://www.roblox.com/communities",
            ),
        ];
        let destination_width = ui.available_width();
        let destination_columns = responsive_columns(destination_width, 250.0, 12.0, 3);
        let destination_card_width =
            responsive_card_width(destination_width, destination_columns, 12.0);
        ui.horizontal_wrapped(|cards| {
            for (title, description, url) in destinations {
                egui::Frame::new()
                    .fill(phenoix_ui::theme::SURFACE)
                    .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(16))
                    .show(cards, |card| {
                        let inner_width = (destination_card_width - 32.0).max(180.0);
                        card.set_min_width(inner_width);
                        card.set_max_width(inner_width);
                        card.set_min_height(150.0);
                        card.label(
                            RichText::new(title)
                                .strong()
                                .size(17.0)
                                .color(phenoix_ui::theme::TEXT),
                        );
                        card.label(
                            RichText::new(description)
                                .small()
                                .color(phenoix_ui::theme::MUTED),
                        );
                        card.add_space(8.0);
                        card.hyperlink_to("Open official destination", url);
                    });
                cards.add_space(8.0);
            }
        });
        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 16, 14))
            .stroke(Stroke::new(1.0, Color32::from_rgb(49, 37, 28)))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |note| {
                note.label(RichText::new("OFFICIAL SERVICES ONLY").small().strong().color(phenoix_ui::theme::GOLD));
                note.label(RichText::new("Links are opened externally. Phoinex does not read, send or automate messages, place trades or scrape marketplace listings.").small().color(phenoix_ui::theme::MUTED));
            });
    }
}
