#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod helper;
mod icons;
mod model;
mod module_api;
mod modules;
mod service;
mod ui_kit;

use app::AladenHubApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([64.0, 64.0])
            .with_resizable(true)
            .with_decorations(false)
            .with_always_on_top(),
        ..Default::default()
    };

    eframe::run_native(
        "Aladen Hub (Rust)",
        options,
        Box::new(|cc| Ok(Box::new(AladenHubApp::new(cc)))),
    )
}
