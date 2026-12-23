//! Reusable Phoinex presentation components.
use crate::theme;
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .strong()
                .color(Color32::from_rgb(24, 17, 11)),
        )
        .fill(theme::GOLD)
        .stroke(Stroke::new(1.0, Color32::from_rgb(255, 211, 132)))
        .corner_radius(egui::CornerRadius::same(9))
        .min_size(egui::vec2(0.0, 40.0)),
    )
    .clicked()
}

pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(theme::TEXT))
            .fill(theme::SURFACE_RAISED)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(egui::vec2(0.0, 38.0)),
    )
    .clicked()
}

pub fn danger_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(theme::TEXT))
            .fill(Color32::from_rgb(68, 27, 29))
            .stroke(Stroke::new(1.0, theme::CRIMSON))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(egui::vec2(0.0, 38.0)),
    )
    .clicked()
}

/// Draw a navigation destination using vector strokes rather than font glyphs.
/// This avoids missing-glyph boxes on Windows font configurations.
pub fn navigation_button(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    selected: bool,
    expanded: bool,
    height: f32,
) -> bool {
    let width = ui.available_width().max(40.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered();
    let fill = if selected {
        theme::NAV_SELECTED
    } else if hovered {
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(8), fill);
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            egui::CornerRadius::same(2),
            theme::ORANGE,
        );
    }

    let icon_size = 19.0;
    let icon_center = if expanded {
        Pos2::new(rect.left() + 25.0, rect.center().y)
    } else {
        rect.center()
    };
    paint_icon(
        ui.painter(),
        icon,
        icon_center,
        icon_size,
        if selected { theme::GOLD } else { theme::TEXT },
    );
    if expanded {
        ui.painter().text(
            Pos2::new(rect.left() + 47.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            if selected { theme::GOLD } else { theme::TEXT },
        );
    }
    response.on_hover_text(label).clicked()
}

/// Draws a compact line icon inside a square region. All icons share a 24-unit
/// coordinate system so their stroke and visual weight remain consistent.
pub fn paint_icon(painter: &egui::Painter, name: &str, center: Pos2, size: f32, color: Color32) {
    let scale = size / 24.0;
    let point = |x: f32, y: f32| center + Vec2::new((x - 12.0) * scale, (y - 12.0) * scale);
    let stroke = Stroke::new((1.7 * scale).max(1.2), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    match name {
        "home" => {
            line((3.0, 11.0), (12.0, 3.5));
            line((12.0, 3.5), (21.0, 11.0));
            line((6.0, 9.0), (6.0, 20.0));
            line((18.0, 9.0), (18.0, 20.0));
            line((6.0, 20.0), (18.0, 20.0));
            line((10.0, 20.0), (10.0, 14.0));
            line((14.0, 20.0), (14.0, 14.0));
        }
        "games" => {
            for (x, y) in [(4.0, 4.0), (13.0, 4.0), (4.0, 13.0), (13.0, 13.0)] {
                painter.rect_stroke(
                    Rect::from_min_max(point(x, y), point(x + 7.0, y + 7.0)),
                    egui::CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        "accounts" => {
            painter.circle_stroke(point(12.0, 8.0), 4.0 * scale, stroke);
            painter.add(egui::Shape::line(
                vec![
                    point(4.0, 21.0),
                    point(5.5, 17.0),
                    point(9.0, 15.0),
                    point(15.0, 15.0),
                    point(18.5, 17.0),
                    point(20.0, 21.0),
                ],
                stroke,
            ));
        }
        "communities" => {
            painter.circle_stroke(point(8.0, 9.0), 4.0 * scale, stroke);
            painter.circle_stroke(point(17.0, 10.0), 3.0 * scale, stroke);
            line((2.5, 21.0), (3.5, 17.0));
            line((3.5, 17.0), (8.0, 15.0));
            line((8.0, 15.0), (12.5, 17.0));
            line((12.5, 17.0), (13.5, 21.0));
            line((15.0, 15.0), (19.5, 16.0));
            line((19.5, 16.0), (21.0, 20.0));
        }
        "destinations" => {
            line((5.0, 19.0), (19.0, 5.0));
            line((9.0, 5.0), (19.0, 5.0));
            line((19.0, 5.0), (19.0, 15.0));
            line((4.0, 9.0), (4.0, 20.0));
            line((4.0, 20.0), (15.0, 20.0));
        }
        "monitor" => {
            line((3.0, 20.0), (21.0, 20.0));
            line((4.0, 17.0), (4.0, 12.0));
            line((9.0, 17.0), (9.0, 7.0));
            line((14.0, 17.0), (14.0, 10.0));
            line((19.0, 17.0), (19.0, 4.0));
        }
        "library" => {
            line((4.0, 5.0), (20.0, 5.0));
            line((4.0, 10.0), (20.0, 10.0));
            line((4.0, 15.0), (20.0, 15.0));
            line((4.0, 20.0), (20.0, 20.0));
            line((4.0, 4.0), (4.0, 20.0));
            line((20.0, 4.0), (20.0, 20.0));
        }
        "configuration" | "settings" => {
            painter.circle_stroke(point(12.0, 12.0), 7.0 * scale, stroke);
            painter.circle_stroke(point(12.0, 12.0), 2.5 * scale, stroke);
            for angle in [0.0_f32, 90.0, 180.0, 270.0] {
                let radians = angle.to_radians();
                let a = point(12.0 + radians.cos() * 8.0, 12.0 + radians.sin() * 8.0);
                let b = point(12.0 + radians.cos() * 10.5, 12.0 + radians.sin() * 10.5);
                painter.line_segment([a, b], stroke);
            }
        }
        "screenshots" => {
            painter.rect_stroke(
                Rect::from_min_max(point(3.0, 5.0), point(21.0, 19.0)),
                egui::CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_stroke(point(8.0, 9.0), 1.5 * scale, stroke);
            painter.add(egui::Shape::line(
                vec![
                    point(4.5, 17.0),
                    point(10.0, 12.0),
                    point(13.0, 15.0),
                    point(16.0, 11.0),
                    point(20.0, 17.0),
                ],
                stroke,
            ));
        }
        "diagnostics" => {
            painter.add(egui::Shape::line(
                vec![
                    point(2.0, 13.0),
                    point(7.0, 13.0),
                    point(9.0, 7.0),
                    point(12.0, 18.0),
                    point(15.0, 10.0),
                    point(17.0, 13.0),
                    point(22.0, 13.0),
                ],
                stroke,
            ));
        }
        _ => {
            painter.circle_stroke(center, size * 0.38, stroke);
            painter.circle_filled(center, size * 0.10, color);
        }
    }
}

/// Calculate a responsive card-column count using the actual available width.
pub fn responsive_columns(
    available_width: f32,
    minimum_card_width: f32,
    gap: f32,
    maximum_columns: usize,
) -> usize {
    if !available_width.is_finite()
        || !minimum_card_width.is_finite()
        || minimum_card_width <= 0.0
        || maximum_columns == 0
    {
        return 1;
    }
    let gap = gap.max(0.0);
    let count = ((available_width.max(0.0) + gap) / (minimum_card_width + gap)).floor() as usize;
    count.clamp(1, maximum_columns)
}

/// Return the equal card width after reserving the requested inter-card gaps.
pub fn responsive_card_width(available_width: f32, columns: usize, gap: f32) -> f32 {
    let columns = columns.max(1);
    ((available_width.max(0.0) - gap.max(0.0) * (columns - 1) as f32) / columns as f32).max(1.0)
}

pub fn page_header(ui: &mut egui::Ui, eyebrow: &str, title: &str, description: &str) {
    ui.vertical(|ui| {
        if !eyebrow.is_empty() {
            ui.label(
                RichText::new(eyebrow.to_uppercase())
                    .small()
                    .strong()
                    .color(theme::GOLD),
            );
            ui.add_space(3.0);
        }
        ui.heading(RichText::new(title).size(29.0).strong().color(theme::TEXT));
        if !description.is_empty() {
            ui.label(RichText::new(description).color(theme::MUTED));
        }
    });
    ui.add_space(10.0);
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, theme::BORDER),
    );
    ui.add_space(12.0);
}

pub fn section_label(ui: &mut egui::Ui, label: &str) {
    ui.label(
        RichText::new(label.to_uppercase())
            .small()
            .strong()
            .color(theme::GOLD),
    );
}

pub fn status_badge(ui: &mut egui::Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            24,
        ))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 100),
        ))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(label).small().strong().color(color));
        });
}

pub fn surface_card<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(15))
        .show(ui, add_contents)
        .inner
}

pub fn metric_card(ui: &mut egui::Ui, title: &str, value: &str, caption: &str) {
    egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(142.0);
            ui.set_max_width(240.0);
            section_label(ui, title);
            ui.label(RichText::new(value).size(25.0).strong().color(theme::TEXT));
            ui.label(RichText::new(caption).small().color(theme::MUTED));
        });
}

pub fn info_tile(ui: &mut egui::Ui, title: &str, caption: &str) {
    surface_card(ui, |ui| {
        ui.label(RichText::new(title).strong().color(theme::TEXT));
        ui.label(RichText::new(caption).small().color(theme::MUTED));
    });
}

pub fn empty_panel(ui: &mut egui::Ui, title: &str, description: &str) {
    let width = ui.available_width().max(1.0);
    egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(22))
        .show(ui, |ui| {
            ui.set_min_width(width - 44.0);
            ui.set_max_width(width - 44.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(title).size(17.0).strong().color(theme::TEXT));
                ui.add_space(4.0);
                ui.label(RichText::new(description).small().color(theme::MUTED));
            });
        });
}

/// Render a compact CPU-history chart for percentages sampled by the caller.
pub fn sparkline_chart(ui: &mut egui::Ui, title: &str, values: &[f32], height: f32) {
    let width = ui.available_width().max(180.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(11), theme::SURFACE_RAISED);
    painter.text(
        rect.left_top() + egui::vec2(12.0, 8.0),
        egui::Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(11.0),
        theme::MUTED,
    );

    let graph = egui::Rect::from_min_max(
        rect.left_top() + egui::vec2(12.0, 28.0),
        rect.right_bottom() - egui::vec2(12.0, 9.0),
    );
    for fraction in [0.25_f32, 0.5, 0.75] {
        let y = graph.bottom() - graph.height() * fraction;
        painter.line_segment(
            [egui::pos2(graph.left(), y), egui::pos2(graph.right(), y)],
            Stroke::new(1.0, theme::BORDER),
        );
    }
    if values.is_empty() {
        painter.text(
            graph.center(),
            egui::Align2::CENTER_CENTER,
            "Waiting for CPU samples",
            egui::FontId::proportional(12.0),
            theme::MUTED,
        );
        return;
    }
    if values.len() == 1 {
        let y = graph.bottom() - graph.height() * (values[0].clamp(0.0, 100.0) / 100.0);
        painter.line_segment(
            [egui::pos2(graph.left(), y), egui::pos2(graph.right(), y)],
            Stroke::new(2.0, theme::GOLD),
        );
        return;
    }

    let last = (values.len() - 1) as f32;
    let points = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let x = graph.left() + graph.width() * (index as f32 / last);
            let y = graph.bottom() - graph.height() * (value.clamp(0.0, 100.0) / 100.0);
            egui::pos2(x, y)
        })
        .collect::<Vec<_>>();
    painter.add(egui::Shape::line(points, Stroke::new(2.2, theme::GOLD)));
}

#[cfg(test)]
mod layout_tests {
    use super::{responsive_card_width, responsive_columns};

    #[test]
    fn responsive_columns_never_exceed_the_available_width() {
        assert_eq!(responsive_columns(230.0, 240.0, 12.0, 4), 1);
        assert_eq!(responsive_columns(492.0, 240.0, 12.0, 4), 2);
        assert_eq!(responsive_columns(744.0, 240.0, 12.0, 4), 3);
        assert_eq!(responsive_columns(996.0, 240.0, 12.0, 4), 4);
    }

    #[test]
    fn responsive_card_width_accounts_for_gaps() {
        assert!((responsive_card_width(744.0, 3, 12.0) - 240.0).abs() < 0.01);
        assert!((responsive_card_width(492.0, 2, 12.0) - 240.0).abs() < 0.01);
    }

    #[test]
    fn responsive_columns_handles_invalid_input_safely() {
        assert_eq!(responsive_columns(f32::NAN, 240.0, 12.0, 4), 1);
        assert_eq!(responsive_columns(900.0, 0.0, 12.0, 4), 1);
        assert_eq!(responsive_columns(900.0, 240.0, 12.0, 0), 1);
    }
}
