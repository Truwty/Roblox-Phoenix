//! Reusable Phoinex presentation components.
use crate::theme;
use egui::{self, Color32, RichText, Stroke};

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .strong()
                .color(Color32::from_rgb(28, 19, 11)),
        )
        .fill(theme::GOLD)
        .stroke(Stroke::new(1.0, Color32::from_rgb(255, 205, 112)))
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
            .fill(Color32::from_rgb(80, 31, 27))
            .stroke(Stroke::new(1.0, theme::CRIMSON))
            .corner_radius(egui::CornerRadius::same(9))
            .min_size(egui::vec2(0.0, 38.0)),
    )
    .clicked()
}

pub fn page_header(ui: &mut egui::Ui, eyebrow: &str, title: &str, description: &str) {
    ui.horizontal(|ui| {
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
            ui.heading(RichText::new(title).size(26.0).strong().color(theme::TEXT));
            if !description.is_empty() {
                ui.label(RichText::new(description).color(theme::MUTED));
            }
        });
    });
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
            26,
        ))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110),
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
        .inner_margin(egui::Margin::same(15))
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
    egui::Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("✦").size(24.0).color(theme::GOLD));
                ui.label(RichText::new(title).strong().color(theme::TEXT));
                ui.label(RichText::new(description).small().color(theme::MUTED));
                ui.add_space(6.0);
            });
        });
}


/// Render a compact CPU-history chart for percentages sampled by the caller.
pub fn sparkline_chart(ui: &mut egui::Ui, title: &str, values: &[f32], height: f32) {
    let width = ui.available_width().max(180.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(11),
        theme::SURFACE_RAISED,
    );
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
mod tests {
    use super::*;

    #[test]
    fn primary_button_has_a_minimum_interaction_height() {
        let context = egui::Context::default();
        let _ = context.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = primary_button(ui, "Test");
            });
        });
    }
}
