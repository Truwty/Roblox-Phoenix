#![forbid(unsafe_code)]

//! Shared Phoinex presentation system. This crate contains reusable styling
//! and widgets only; application state and platform services remain in phenoix-app.

pub mod components;
pub mod theme;

pub use components::{
    danger_button, empty_panel, info_tile, metric_card, navigation_button, paint_icon,
    page_header, primary_button, responsive_card_width, responsive_columns, secondary_button,
    section_label, sparkline_chart, status_badge, surface_card,
};
