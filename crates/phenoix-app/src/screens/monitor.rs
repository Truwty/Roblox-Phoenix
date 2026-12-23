//! monitor screen rendering.
#![allow(clippy::too_many_lines)]
use super::super::*;
use phenoix_ui::components::sparkline_chart;

impl PhoinexApp {
    #[cfg(windows)]
    pub(crate) fn render_process_monitor(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Live Windows telemetry",
            "Roblox Player monitor",
            "Read-only metrics for the verified official Player process. No process-memory access or game-code changes.",
        );

        ui.horizontal_wrapped(|actions| {
            if primary_button(actions, "Focus Roblox") {
                self.focus_roblox();
            }
            if secondary_button(
                actions,
                if self.mute_restore_volume.is_some() {
                    "Restore Roblox audio"
                } else {
                    "Mute Roblox audio"
                },
            ) {
                self.toggle_roblox_mute();
            }
            if secondary_button(
                actions,
                if self.hud_open {
                    "HUD is open"
                } else {
                    "Open second-screen HUD"
                },
            ) {
                self.hud_open = true;
            }
            if secondary_button(actions, "Refresh now") {
                self.last_process_refresh = None;
                self.refresh_process_metrics();
            }
        });
        ui.add_space(12.0);

        if let Some(error) = &self.monitor_error {
            egui::Frame::new()
                .fill(Color32::from_rgb(48, 20, 18))
                .stroke(Stroke::new(1.0, phenoix_ui::theme::CRIMSON))
                .corner_radius(egui::CornerRadius::same(11))
                .inner_margin(14.0)
                .show(ui, |panel| {
                    panel.label(
                        RichText::new("ROBLOX PLAYER NOT DETECTED")
                            .small()
                            .strong()
                            .color(phenoix_ui::theme::CRIMSON),
                    );
                    panel.label(error);
                });
        } else if self.monitor_rows.is_empty() {
            empty_panel(
                ui,
                "Waiting for telemetry",
                "Start the official Roblox Player to see process metrics here. Phoinex checks only the verified process metadata it needs.",
            );
        }

        if !self.monitor_rows.is_empty() {
            ui.horizontal_wrapped(|heading| {
                section_label(heading, "Detected Roblox Player processes");
                status_badge(
                    heading,
                    &format!("{} detected", self.monitor_rows.len()),
                    phenoix_ui::theme::SUCCESS,
                );
            });
            ui.add_space(8.0);
        }

        for row in self.monitor_rows.clone() {
            surface_card(ui, |panel| {
                panel.horizontal(|heading| {
                    heading.label(
                        RichText::new(format!("Roblox Player · PID {}", row.metrics.process_id))
                            .strong()
                            .color(phenoix_ui::theme::TEXT),
                    );
                    heading.with_layout(egui::Layout::right_to_left(Align::Center), |status| {
                        status_badge(
                            status,
                            if row.metrics.is_foreground {
                                "FOREGROUND"
                            } else {
                                "RUNNING · BACKGROUND"
                            },
                            if row.metrics.is_foreground {
                                phenoix_ui::theme::SUCCESS
                            } else {
                                phenoix_ui::theme::MUTED
                            },
                        );
                    });
                });
                panel.add_space(12.0);
                panel.horizontal_wrapped(|metrics| {
                    metric_card(
                        metrics,
                        "CPU · ONE CORE",
                        &row.cpu_percent
                            .map(|value| format!("{value:.1}%"))
                            .unwrap_or_else(|| "—".to_owned()),
                        "Process CPU-time delta",
                    );
                    metric_card(
                        metrics,
                        "WORKING SET",
                        &format_bytes(row.metrics.working_set_bytes),
                        "Resident memory",
                    );
                    metric_card(
                        metrics,
                        "PRIVATE BYTES",
                        &format_bytes(row.metrics.private_bytes),
                        "Private process allocation",
                    );
                    metric_card(
                        metrics,
                        "UPTIME",
                        &format_duration(row.metrics.uptime_seconds),
                        "Since process start",
                    );
                });
                panel.add_space(12.0);
                sparkline_chart(
                    panel,
                    "CPU HISTORY · PERCENT OF ONE LOGICAL CORE",
                    &row.cpu_history,
                    116.0,
                );
            });
            ui.add_space(10.0);
        }

        surface_card(ui, |note| {
            section_label(note, "Metrics Phoinex does not claim to measure");
            note.add_space(5.0);
            note.label(
                RichText::new("FPS and frame time are unavailable through the current non-invasive telemetry path.")
                    .small()
                    .color(phenoix_ui::theme::MUTED),
            );
            note.label(
                RichText::new("The Network Helper checks public HTTPS endpoint reachability; it is not in-game server ping.")
                    .small()
                    .color(phenoix_ui::theme::MUTED),
            );
            note.label(
                RichText::new(
                    "AFK state is not inferred. Phoinex does not monitor player input or activity.",
                )
                .small()
                .color(phenoix_ui::theme::MUTED),
            );
            note.add_space(6.0);
            if secondary_button(note, "Open Feature Library") {
                self.section = Section::Modules;
                self.active_feature = None;
                self.submitted_search = None;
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
                                RichText::new("P  PHOINEX")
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
