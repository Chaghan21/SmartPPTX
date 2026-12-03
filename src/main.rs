// Inget konsolfönster i release-bygget.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod convert;
mod drives;
mod eject;
mod encode;
mod pipeline;
mod powerpoint;
mod preview;
mod process;
mod profiles;
mod screen;
mod thumbs;
mod tools;
mod transitions;

use eframe::egui;

/// Fönsterikon (titelrad och aktivitetsfält): största bilden i assets/icon.ico.
/// Samma fil bäddas in som exe-ikon av build.rs.
fn window_icon() -> Option<egui::IconData> {
    let ico: &[u8] = include_bytes!("../assets/icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let (_, png) = (0..count)
        .map(|i| {
            let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let width = if e[0] == 0 { 256 } else { e[0] as u32 };
            let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
            let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
            (width, &ico[offset..offset + size])
        })
        .max_by_key(|(w, _)| *w)?;
    eframe::icon_data::from_png_bytes(png).ok()
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SmartPPTX")
        .with_inner_size([960.0, 600.0])
        .with_min_inner_size([800.0, 500.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("SmartPPTX", options, Box::new(|cc| Ok(Box::new(app::SmartApp::new(cc)))))
}
