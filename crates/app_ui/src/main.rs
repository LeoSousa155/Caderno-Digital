#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod book_renderer;
mod bookshelf_ui;
mod cover_editor;
mod fonts;
mod notebook_view;
mod ribbon_ui;
mod textures;
mod updater;

use std::sync::Arc;

use app::CadernoApp;
use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Caderno Digital")
        .with_inner_size([1280.0, 840.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Caderno Digital",
        options,
        Box::new(|cc| Ok(Box::new(CadernoApp::new(&cc.egui_ctx)))),
    )
}
