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
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("DISCORD SUPPORT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new("Announcements, help and community discussion.")
                        .color(Color32::from_rgb(245, 239, 230)),
                );
                ui.hyperlink_to(
                    "Join the Phoinex Discord support server",
                    "https://discord.gg/Qbgcjfk5S7",
                );
            });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("YAPIN SUPPORT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new("A second support and community destination.")
                        .color(Color32::from_rgb(245, 239, 230)),
                );
                ui.hyperlink_to(
                    "Open the Phoinex Yapin server",
                    "https://yapin.gg/invite/SNZR",
                );
            });
        ui.add_space(14.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX COMMUNITIES")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label("Browse and manage Roblox communities on Roblox itself.");
                ui.hyperlink_to(
                    "Open official Roblox Communities",
                    "https://www.roblox.com/communities",
                );
            });

        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("YOUR COMMUNITY BOOKMARKS")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new(
                        "Save public Discord, Yapin or Roblox Communities links for quick access.",
                    )
                    .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Name");
                        ui.add_sized(
                            [210.0, 34.0],
                            TextEdit::singleline(&mut self.community_bookmark_name)
                                .hint_text("Community name"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("HTTPS invite / community URL");
                        ui.add_sized(
                            [400.0, 34.0],
                            TextEdit::singleline(&mut self.community_bookmark_url)
                                .hint_text("https://discord.gg/..."),
                        );
                    });
                    if primary_button(ui, "Add bookmark") {
                        self.add_community_bookmark();
                    }
                });
                ui.add_space(10.0);
                let items = self
                    .community_bookmarks
                    .as_ref()
                    .map(CommunityBookmarkStore::list)
                    .unwrap_or_default();
                if items.is_empty() {
                    ui.label(
                        RichText::new("No custom community bookmarks saved.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                }
                let mut remove_id = None;
                for item in items {
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(&item.name, &item.url);
                        ui.label(
                            RichText::new(&item.url)
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if ui.small_button("Remove").clicked() {
                            remove_id = Some(item.id);
                        }
                    });
                }
                if let Some(id) = remove_id {
                    self.remove_community_bookmark(id);
                }
            });
        if let Some(error) = &self.community_bookmark_error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }

    pub(crate) fn render_marketplace(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "External destinations",
            "Marketplace",
            "Open Roblox's official Marketplace and Creator Store. Phoinex does not mirror listings or handle trades.",
        );
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX AVATAR SHOP")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Browse avatar items and accessories on the official Roblox website.");
                ui.hyperlink_to("Open Roblox Marketplace", "https://www.roblox.com/catalog");
            });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CREATOR STORE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Creator assets and tools stay on Roblox's official destination.");
                ui.hyperlink_to(
                    "Open Roblox Creator Store",
                    "https://create.roblox.com/store",
                );
            });
    }

    pub(crate) fn render_chat(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "External destinations",
            "Roblox Messages",
            "Continue conversations through Roblox's official website or application. Phoinex never reads or sends messages.",
        );
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX MESSAGES")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Open the official Roblox messaging destination in your default browser.");
                ui.hyperlink_to("Open Roblox Messages", "https://www.roblox.com/messages");
            });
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
        ui.horizontal_wrapped(|cards| {
            for (title, description, url) in destinations {
                egui::Frame::new()
                    .fill(phenoix_ui::theme::SURFACE)
                    .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(16))
                    .show(cards, |card| {
                        card.set_min_width(255.0);
                        card.set_max_width(340.0);
                        card.set_min_height(132.0);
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
                        card.hyperlink_to("Open official destination ↗", url);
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
