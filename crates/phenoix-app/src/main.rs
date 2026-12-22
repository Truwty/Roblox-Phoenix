#![forbid(unsafe_code)]

use eframe::egui;
use tracing_subscriber::EnvFilter;

struct PhenoixApp;

impl eframe::App for PhenoixApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        phenoix_ui::render(ctx);
    }
}

fn main() -> eframe::Result<()> {
    let _initial_launch_state = phenoix_core::LaunchState::Idle;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Roblox Phenoix")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Roblox Phenoix",
        options,
        Box::new(|_creation_context| Ok(Box::new(PhenoixApp))),
    )
}
