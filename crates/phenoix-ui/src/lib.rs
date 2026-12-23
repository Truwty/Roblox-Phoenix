#![forbid(unsafe_code)]

//! Safe egui presentation layer. Platform operations live in dedicated crates.

use egui::{Align, Color32, FontFamily, Layout, RichText, Stroke};

/// Top-level navigation selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppSection {
    Accounts,
    #[default]
    Library,
    Mods,
    Profiles,
    Diagnostics,
    Settings,
}

impl AppSection {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Accounts, "Accounts"),
        (Self::Library, "Library"),
        (Self::Mods, "Mods"),
        (Self::Profiles, "Profiles"),
        (Self::Diagnostics, "Diagnostics"),
        (Self::Settings, "Settings"),
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Accounts => "Accounts",
            Self::Library => "Feature library",
            Self::Mods => "Mod configuration",
            Self::Profiles => "Profiles",
            Self::Diagnostics => "Diagnostics",
            Self::Settings => "Settings",
        }
    }
}

/// Render the shell. Navigation is owned by the application layer and changes only on click.
pub fn render(ui: &mut egui::Ui, active: &mut AppSection) {
    let bg = Color32::from_rgb(15, 13, 12);
    let panel = Color32::from_rgb(24, 20, 18);
    let elevated = Color32::from_rgb(39, 29, 23);
    let border = Color32::from_rgb(58, 41, 32);
    let text = Color32::from_rgb(245, 239, 230);
    let muted = Color32::from_rgb(165, 154, 143);
    let copper = Color32::from_rgb(255, 122, 26);

    ui.ctx().set_visuals(egui::Visuals::dark());
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(bg).inner_margin(16.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("PHOINEX").strong().size(17.0).color(text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("EARLY DEVELOPMENT").small().color(muted));
                });
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                for (section, label) in AppSection::ALL {
                    let selected = *active == section;
                    let response = ui.add(
                        egui::Button::new(
                            RichText::new(label).color(if selected { copper } else { text }),
                        )
                        .fill(if selected { elevated } else { panel })
                        .stroke(Stroke::new(1.0, if selected { copper } else { border }))
                        .corner_radius(egui::CornerRadius::same(4)),
                    );
                    if response.clicked() {
                        *active = section;
                    }
                }
            });

            ui.add_space(24.0);
            ui.label(RichText::new(active.title()).color(text).size(22.0).strong());
            ui.add_space(4.0);
            ui.label(
                RichText::new("External Windows tools and Phoinex-owned data only.")
                    .color(muted),
            );
            ui.add_space(16.0);

            egui::Frame::new()
                .fill(panel)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(16.0)
                .show(ui, |ui| match active {
                    AppSection::Accounts => {
                        section_label(ui, "LOCAL ACCOUNT PROFILES", muted);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("No local profiles configured.")
                                .strong()
                                .color(text),
                        );
                        ui.label(
                            RichText::new(
                                "Profiles store labels and preferences only. Roblox sign-in stays in the official client.",
                            )
                            .color(muted),
                        );
                    }
                    AppSection::Library => {
                        section_label(ui, "BUILT-IN FEATURES", muted);
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                "12 statically compiled features are defined in the project catalogue.",
                            )
                            .color(text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Open the Mods section to review the current feature scope. Features not yet implemented are clearly marked.",
                            )
                            .color(muted),
                        );
                    }
                    AppSection::Mods => {
                        section_label(ui, "FEATURE AVAILABILITY", muted);
                        ui.add_space(10.0);
                        for (name, status) in [
                            ("Frame Pacer", "Specification"),
                            ("Phoinex Asset Packs", "Specification"),
                            ("Read-only FFlag Catalogue", "Specification"),
                            ("Audio Bus", "Specification"),
                            ("Screenshot Effects", "Specification"),
                            ("Input Guard", "Specification"),
                            ("Activity Sanitiser", "Specification"),
                            ("Screenshot Vault", "Specification"),
                            ("Network Helper", "Specification"),
                            ("Crash Forensics", "Partial implementation"),
                            ("RAM Parker", "Specification"),
                            ("Modpack Profiles", "Specification"),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(name).color(text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(status)
                                            .family(FontFamily::Monospace)
                                            .small()
                                            .color(muted),
                                    );
                                });
                            });
                            ui.add(egui::Separator::default().spacing(5.0));
                        }
                    }
                    AppSection::Profiles => {
                        section_label(ui, "PROFILE INHERITANCE", muted);
                        ui.add_space(10.0);
                        ui.label(RichText::new("Base → Account → Game").monospace().color(copper));
                        ui.add_space(5.0);
                        ui.label(
                            RichText::new(
                                "Later layers override only schema-approved Phoinex settings. Imported packs cannot run executable code.",
                            )
                            .color(muted),
                        );
                    }
                    AppSection::Diagnostics => {
                        section_label(ui, "DIAGNOSTIC EXPORT", muted);
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("No diagnostic bundle has been generated.")
                                .strong()
                                .color(text),
                        );
                        ui.label(
                            RichText::new(
                                "Exports require user confirmation and redact credentials, local paths and identifiers.",
                            )
                            .color(muted),
                        );
                    }
                    AppSection::Settings => {
                        section_label(ui, "APPLICATION SETTINGS", muted);
                        ui.add_space(10.0);
                        ui.label(RichText::new("Data location").color(muted));
                        ui.label(
                            RichText::new("%LOCALAPPDATA%\\RobloxPhoinex\\")
                                .family(FontFamily::Monospace)
                                .color(text),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "A portable.flag file beside the executable selects .\\phenoix_data\\ instead.",
                            )
                            .color(muted),
                        );
                    }
                });

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("RSS  — MB")
                            .family(FontFamily::Monospace)
                            .color(muted),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new("ACCOUNT  NONE")
                            .family(FontFamily::Monospace)
                            .color(muted),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new("UPDATE  —")
                            .family(FontFamily::Monospace)
                            .color(muted),
                    );
                });
            });
        });
}

fn section_label(ui: &mut egui::Ui, title: &str, color: Color32) {
    ui.label(RichText::new(title).small().strong().color(color));
}

pub mod components;
pub mod theme;

pub use components::{danger_button, empty_panel, info_tile, metric_card, page_header, primary_button, secondary_button, section_label, status_badge, surface_card};
