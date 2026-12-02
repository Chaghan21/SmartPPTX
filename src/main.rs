// Inget konsolfönster i release-bygget.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod convert;
mod drives;
mod encode;
mod pipeline;
mod powerpoint;
mod preview;
mod process;
mod profiles;
mod screen;
mod tools;
mod transitions;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SmartPPTX")
            .with_inner_size([960.0, 600.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native("SmartPPTX", options, Box::new(|cc| Ok(Box::new(app::SmartApp::new(cc)))))
}
