#![forbid(unsafe_code)]

//! Shared Phoinex presentation system. This crate contains reusable styling
//! and widgets only; application state and platform services remain in phenoix-app.

pub mod components;
pub mod theme;

pub use components::{
    danger_button, empty_panel, info_tile, metric_card, page_header, primary_button,
    secondary_button, section_label, status_badge, sparkline_chart, surface_card,
};
