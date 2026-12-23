//! monitor screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_process_monitor(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Roblox Player monitor").size(24.0).strong());
        ui.label(RichText::new("Read-only metrics for the verified official Windows Player process. Phoinex never reads process memory or changes game code.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Focus Roblox") {
                self.focus_roblox();
            }
            if ui.button("Mute / restore audio").clicked() {
                self.toggle_roblox_mute();
            }
            if ui
                .button(if self.hud_open {
                    "HUD is open"
                } else {
                    "Open second-screen HUD"
                })
                .clicked()
            {
                self.hud_open = true;
            }
            if ui.button("Refresh now").clicked() {
                self.last_process_refresh = None;
                self.refresh_process_metrics();
            }
        });
        ui.add_space(12.0);

        if let Some(error) = &self.monitor_error {
            empty_panel(ui, "Roblox Player not detected", error);
        } else if self.monitor_rows.is_empty() {
            empty_panel(
                ui,
                "Waiting for telemetry",
                "Start the official Roblox Player to see process metrics here.",
            );
        }

        for row in self.monitor_rows.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgb(24, 20, 18))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ROBLOX PLAYER")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let (label, color) = if row.metrics.is_foreground {
                                ("FOREGROUND", Color32::from_rgb(133, 176, 137))
                            } else {
                                ("RUNNING", Color32::from_rgb(169, 151, 132))
                            };
                            ui.label(RichText::new(label).small().strong().color(color));
                        });
                    });
                    ui.label(
                        RichText::new(format!("PID {}", row.metrics.process_id))
                            .small()
                            .monospace()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        metric_card(
                            ui,
                            "CPU · ONE CORE",
                            &row.cpu_percent
                                .map(|value| format!("{value:.1}%"))
                                .unwrap_or_else(|| "—".to_owned()),
                            "Process CPU time delta",
                        );
                        metric_card(
                            ui,
                            "WORKING SET",
                            &format_bytes(row.metrics.working_set_bytes),
                            "Resident memory",
                        );
                        metric_card(
                            ui,
                            "UPTIME",
                            &format_duration(row.metrics.uptime_seconds),
                            "Since process start",
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("CPU history  {}", sparkline(&row.cpu_history)))
                            .monospace()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Private bytes · {}",
                            format_bytes(row.metrics.private_bytes)
                        ))
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                    );
                });
            ui.add_space(8.0);
        }

        ui.add_space(8.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("METRICS THAT ARE NOT AVAILABLE").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label("FPS / frame time  —  not available; no reliable, non-invasive Roblox frame telemetry provider is enabled.");
                ui.label("Game server ping  —  not available; the Network Helper checks fixed public HTTPS endpoints and is not an in-game ping.");
                ui.label("AFK state  —  not inferred. Phoinex does not watch player input or activity.");
                if ui.button("Open feature library / connectivity tools").clicked() {
                    self.section = Section::Modules;
                }
            });
    }

    #[cfg(windows)]
    pub(crate) fn render_monitor_hud(&mut self, context: &egui::Context) {
        if !self.hud_open {
            return;
        }

        let title = "Phoinex · Live HUD";
        let viewport = egui::ViewportId::from_hash_of("phoinex-live-hud");
        let rows = self.monitor_rows.clone();
        let account = self
            .active_profile()
            .map(|profile| profile.display_name)
            .unwrap_or_else(|| "No local profile".to_owned());
        let mut close_requested = false;

        context.show_viewport_immediate(
            viewport,
            egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([340.0, 250.0])
                .with_min_inner_size([300.0, 210.0])
                .with_resizable(true),
            |hud, _class| {
                hud.ctx().set_visuals(egui::Visuals::dark());
                if hud.input(|input| input.viewport().close_requested()) {
                    close_requested = true;
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::from_rgb(15, 13, 12))
                            .inner_margin(14.0),
                    )
                    .show(hud, |hud| {
                        hud.horizontal(|hud| {
                            hud.label(
                                RichText::new("✦ PHOINEX")
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            hud.with_layout(egui::Layout::right_to_left(Align::Center), |hud| {
                                hud.label(
                                    RichText::new("LIVE")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(133, 176, 137)),
                                );
                            });
                        });
                        hud.separator();
                        hud.label(
                            RichText::new(account.clone())
                                .strong()
                                .color(Color32::from_rgb(245, 239, 230)),
                        );
                        if let Some(row) = rows.first() {
                            hud.horizontal_wrapped(|hud| {
                                hud.label(
                                    RichText::new(format!(
                                        "CPU {}",
                                        row.cpu_percent
                                            .map(|v| format!("{v:.1}%"))
                                            .unwrap_or_else(|| "—".to_owned())
                                    ))
                                    .monospace(),
                                );
                                hud.label(
                                    RichText::new(format!(
                                        "RAM {}",
                                        format_bytes(row.metrics.working_set_bytes)
                                    ))
                                    .monospace(),
                                );
                            });
                            hud.label(
                                RichText::new(format!(
                                    "UPTIME {}",
                                    format_duration(row.metrics.uptime_seconds)
                                ))
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                            );
                            hud.label(
                                RichText::new(if row.metrics.is_foreground {
                                    "WINDOW · FOREGROUND"
                                } else {
                                    "WINDOW · BACKGROUND"
                                })
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                            );
                            hud.label(
                                RichText::new(sparkline(&row.cpu_history))
                                    .monospace()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                        } else {
                            hud.label("Roblox Player not detected.");
                        }
                        hud.separator();
                        hud.label(
                            RichText::new("FPS —     GAME PING —     AFK —")
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if hud.button("Close HUD").clicked() {
                            close_requested = true;
                        }
                    });
            },
        );

        if close_requested {
            self.hud_open = false;
        }
    }

}
