//! communities screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_communities(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Community spaces").size(24.0).strong());
        ui.label(RichText::new("Official Phoinex support destinations. These links open externally; the launcher does not read messages, track members or automate social activity.").color(Color32::from_rgb(169, 151, 132)));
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
        ui.label(RichText::new("Marketplace").size(24.0).strong());
        ui.label(RichText::new("Use Roblox's official marketplace in your browser. Phoinex does not mirror catalogue discovery, scrape listings or handle trades.").color(Color32::from_rgb(169, 151, 132)));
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
        ui.label(RichText::new("Chat").size(24.0).strong());
        ui.label(RichText::new("Continue conversations through Roblox's official website or application. Phoinex does not read, send or automate messages.").color(Color32::from_rgb(169, 151, 132)));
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

}
