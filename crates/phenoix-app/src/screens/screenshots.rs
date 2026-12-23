//! Screenshot Vault gallery screen.
#![allow(clippy::too_many_lines)]
use super::super::*;

impl PhoinexApp {
    pub(crate) fn render_screenshots(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        page_header(
            ui,
            "Your media",
            "Screenshot Vault",
            "Browse images in a folder you choose. Roblox installation folders are never scanned.",
        );

        surface_card(ui, |toolbar| {
            toolbar.horizontal_wrapped(|toolbar| {
                toolbar.label(
                    RichText::new(format!("{} IMAGES", self.screenshot_entries.len()))
                        .small()
                        .strong()
                        .color(phenoix_ui::theme::GOLD),
                );
                toolbar.add_sized(
                    [240.0, 34.0],
                    TextEdit::singleline(&mut self.screenshot_search)
                        .hint_text("Filter file names…"),
                );
                if secondary_button(toolbar, "Scan folder") {
                    self.refresh_screenshots();
                }
                if secondary_button(toolbar, "Open folder") {
                    self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
                }
                if toolbar
                    .selectable_label(self.screenshot_grid_view, "Grid")
                    .clicked()
                {
                    self.screenshot_grid_view = true;
                }
                if toolbar
                    .selectable_label(!self.screenshot_grid_view, "List")
                    .clicked()
                {
                    self.screenshot_grid_view = false;
                }
            });
            toolbar.label(
                RichText::new(self.screenshot_dir.clone())
                    .small()
                    .monospace()
                    .color(phenoix_ui::theme::MUTED),
            );
        });

        if let Some(error) = &self.screenshot_scan_error {
            ui.add_space(8.0);
            status_badge(ui, "SCAN FAILED", phenoix_ui::theme::CRIMSON);
            ui.colored_label(Color32::LIGHT_RED, error);
        }

        let query = self.screenshot_search.trim().to_ascii_lowercase();
        let entries = self
            .screenshot_entries
            .iter()
            .filter(|entry| {
                query.is_empty()
                    || entry.name.to_ascii_lowercase().contains(&query)
                    || entry
                        .path
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains(&query)
            })
            .cloned()
            .collect::<Vec<_>>();

        const PAGE_SIZE: usize = 48;
        let result_count = entries.len();
        let page_count = result_count.max(1).div_ceil(PAGE_SIZE);
        self.screenshot_page = self.screenshot_page.min(page_count.saturating_sub(1));
        let current_page = self.screenshot_page;
        let page_entries = entries
            .iter()
            .skip(current_page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .cloned()
            .collect::<Vec<_>>();

        ui.add_space(12.0);
        if result_count == 0 {
            if self.screenshot_entries.is_empty() && self.screenshot_scan_error.is_none() {
                empty_panel(
                    ui,
                    "Your gallery is empty",
                    "Choose a screenshot folder in Settings, then scan it to index PNG, JPG, WEBP, BMP and GIF files.",
                );
            } else {
                empty_panel(
                    ui,
                    "No matching images",
                    "Try a different file name or clear the filter.",
                );
            }
        } else if self.screenshot_grid_view {
            let available_width = ui.available_width();
            let columns = responsive_columns(available_width, 220.0, 12.0, 4);
            let card_width = responsive_card_width(available_width, columns, 12.0);
            ui.horizontal_wrapped(|grid| {
                for entry in page_entries {
                    let preview_texture = self
                        .screenshot_preview
                        .as_ref()
                        .filter(|(preview_path, _)| preview_path == &entry.path)
                        .map(|(_, texture)| texture.id());
                    egui::Frame::new()
                        .fill(phenoix_ui::theme::SURFACE)
                        .stroke(Stroke::new(1.0, phenoix_ui::theme::BORDER))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(11))
                        .show(grid, |card| {
                            let inner_width = (card_width - 22.0).max(150.0);
                            card.set_min_width(inner_width);
                            card.set_max_width(inner_width);
                            card.set_min_height(190.0);
                            let thumbnail_size = egui::vec2(inner_width, inner_width * 9.0 / 16.0);
                            if let Some(texture) = preview_texture {
                                card.add(
                                    egui::Image::new((texture, thumbnail_size))
                                        .fit_to_exact_size(thumbnail_size),
                                );
                            } else {
                                let (rect, _) = card.allocate_exact_size(
                                    thumbnail_size,
                                    egui::Sense::hover(),
                                );
                                card.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(8),
                                    Color32::from_rgb(42, 29, 21),
                                );
                                let extension = entry
                                    .path
                                    .extension()
                                    .and_then(|value| value.to_str())
                                    .unwrap_or("IMAGE")
                                    .to_ascii_uppercase();
                                card.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    extension,
                                    egui::FontId::monospace(20.0),
                                    phenoix_ui::theme::GOLD,
                                );
                            }
                            card.add_space(7.0);
                            card.label(
                                RichText::new(&entry.name)
                                    .strong()
                                    .color(phenoix_ui::theme::TEXT),
                            );
                            card.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    format_bytes(entry.size_bytes),
                                    modified_age_label(entry.modified_unix)
                                ))
                                .small()
                                .color(phenoix_ui::theme::MUTED),
                            );
                            card.horizontal_wrapped(|actions| {
                                if primary_button(actions, "Preview") {
                                    self.preview_screenshot(&context, &entry.path);
                                }
                                if secondary_button(actions, "Effects") {
                                    self.effect_source_path =
                                        entry.path.to_string_lossy().into_owned();
                                    self.section = Section::Modules;
                                    self.active_feature = Some("screenshot_effects".to_owned());
                                    self.submitted_search = None;
                                }
                                if actions.small_button("Show").clicked() {
                                    self.show_screenshot_file(&entry.path);
                                }
                            });
                        });
                    grid.add_space(7.0);
                }
            });
        } else {
            for entry in page_entries {
                surface_card(ui, |row| {
                    row.horizontal_wrapped(|row| {
                        row.vertical(|details| {
                            details.label(
                                RichText::new(&entry.name)
                                    .strong()
                                    .color(phenoix_ui::theme::TEXT),
                            );
                            details.label(
                                RichText::new(format!(
                                    "{} · modified {} · {}",
                                    format_bytes(entry.size_bytes),
                                    modified_age_label(entry.modified_unix),
                                    entry.path.display()
                                ))
                                .small()
                                .color(phenoix_ui::theme::MUTED),
                            );
                        });
                        if primary_button(row, "Preview") {
                            self.preview_screenshot(&context, &entry.path);
                        }
                        if secondary_button(row, "Effects") {
                            self.effect_source_path = entry.path.to_string_lossy().into_owned();
                            self.section = Section::Modules;
                            self.active_feature = Some("screenshot_effects".to_owned());
                            self.submitted_search = None;
                        }
                        if row.small_button("Show").clicked() {
                            self.show_screenshot_file(&entry.path);
                        }
                    });
                });
                ui.add_space(6.0);
            }
        }

        if result_count > PAGE_SIZE {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|controls| {
                if secondary_button(controls, "Previous page") && current_page > 0 {
                    self.screenshot_page = current_page - 1;
                }
                controls.label(
                    RichText::new(format!(
                        "PAGE {} OF {} · {} MATCHES",
                        current_page + 1,
                        page_count,
                        result_count
                    ))
                    .small()
                    .strong()
                    .color(phenoix_ui::theme::GOLD),
                );
                if secondary_button(controls, "Next page") && current_page + 1 < page_count {
                    self.screenshot_page = current_page + 1;
                }
            });
        }

        if let Some(error) = &self.screenshot_preview_error {
            ui.add_space(8.0);
            status_badge(ui, "PREVIEW FAILED", phenoix_ui::theme::CRIMSON);
            ui.colored_label(Color32::LIGHT_RED, error);
        }

        let mut close_preview = false;
        if let Some((path, texture)) = &self.screenshot_preview {
            ui.add_space(12.0);
            surface_card(ui, |preview| {
                preview.horizontal(|heading| {
                    heading.label(
                        RichText::new(format!(
                            "PREVIEW · {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ))
                        .small()
                        .strong()
                        .color(phenoix_ui::theme::GOLD),
                    );
                    heading.with_layout(egui::Layout::right_to_left(Align::Center), |actions| {
                        close_preview = secondary_button(actions, "Close preview");
                    });
                });
                preview.add_space(8.0);
                preview.image((texture.id(), texture.size_vec2()));
            });
        }
        if close_preview {
            self.screenshot_preview = None;
        }

        ui.add_space(10.0);
        surface_card(ui, |note| {
            section_label(note, "Privacy and file limits");
            note.label(
                RichText::new("Read-only recursive index · depth capped at 5 · maximum 500 files. Previews are loaded only when requested and are limited to 32 MiB and 4096 × 4096 pixels. Source images are never overwritten.")
                    .small()
                    .color(phenoix_ui::theme::MUTED),
            );
        });
    }
}

fn modified_age_label(timestamp: u64) -> String {
    let modified = UNIX_EPOCH + Duration::from_secs(timestamp);
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    let seconds = age.as_secs();
    if seconds < 60 {
        "just now".to_owned()
    } else if seconds < 3_600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3_600)
    } else if seconds < 604_800 {
        format!("{}d ago", seconds / 86_400)
    } else {
        format!("{}w ago", seconds / 604_800)
    }
}
