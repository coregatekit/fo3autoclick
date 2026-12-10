#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use fo3autoclick::ui::Fo3App;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 620.0])
            .with_min_inner_size([380.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "FO3 League Autoclick",
        options,
        Box::new(|cc| Ok(Box::new(Fo3App::new(cc)))),
    )
}
