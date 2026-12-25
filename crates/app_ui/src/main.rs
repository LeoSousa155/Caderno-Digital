#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod book_renderer;
mod bookshelf_ui;
mod cover_editor;
mod fonts;
mod i18n;
mod icons;
mod notebook_view;
mod pdf_export;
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

/// Constrói a configuração da janela principal.
/// Usa a janela padrão do Windows com barra de título e botões minimizar/maximizar/fechar.
/// A maximização efetiva é enviada no primeiro frame em `CadernoApp::update` para evitar
/// o bug do winit no Windows em que o ícone aparece maximizado mas o tamanho não expande.
fn build_viewport(icon: Option<Arc<egui::IconData>>) -> egui::ViewportBuilder {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Caderno Digital")
        .with_inner_size([1280.0, 840.0])
        .with_decorations(true);

    if let Some(icon) = icon {
        viewport.with_icon(icon)
    } else {
        viewport
    }
}

fn main() -> eframe::Result<()> {
    let viewport = build_viewport(load_app_icon().map(Arc::new));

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_usa_decoracoes_padrao_sem_fullscreen() {
        let viewport = build_viewport(None);
        assert_eq!(viewport.decorations, Some(true));
        assert_ne!(viewport.fullscreen, Some(true));
        assert_eq!(viewport.title.as_deref(), Some("Caderno Digital"));
        // Dimensão de restauro mantida para quando sair do modo maximizado.
        assert_eq!(viewport.inner_size, Some(egui::vec2(1280.0, 840.0).into()));
    }

    #[test]
    fn viewport_usa_icone_quando_disponivel() {
        let icon = load_app_icon();
        let viewport = build_viewport(icon.map(Arc::new));
        assert!(viewport.icon.is_some());
    }
}
