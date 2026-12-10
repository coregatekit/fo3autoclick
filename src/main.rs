#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fo3autoclick::ui::{Fo3App, build_viewport};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: build_viewport(),
        ..Default::default()
    };

    eframe::run_native(
        "FO3 League Autoclick",
        options,
        Box::new(|cc| Ok(Box::new(Fo3App::new(cc)))),
    )
}
