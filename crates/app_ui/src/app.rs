use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use core_model::{
    AppConfig, ColorRgba, CoverStyle, InMemoryNotebookStore, JsonFileNotebookStore, NotebookStore,
    PageNumber, PaperPattern, PaperStyle, StrokePoint,
};
use core_vm::{
    EraserMode, LibraryCommand, LibraryViewModel, NotebookCommand, NotebookViewModel, ShapeKind,
    ToolKind,
};
use eframe::egui;

use crate::book_renderer::{
    ActiveMoveDrag, ActiveSelectionDrag, ActiveShapeDrag, ActiveTextTransform, InlineTextEdit,
};
use crate::bookshelf_ui::{draw_bookshelf, BookshelfAction, BookshelfState};
use crate::cover_editor::{
    draw_cover_editor_modal, draw_info_modal, CoverEditorDraft, NotebookInfoModal,
};
use crate::fonts::register_system_fonts;
use crate::notebook_view::{draw_notebook_view, NotebookViewContext};
use crate::ribbon_ui::{build_text_tool, RibbonState, RibbonTab};
use crate::textures::generate_paper_texture_image;
use crate::updater::{
    apply_update_and_restart, current_app_version, open_url_in_browser, UpdateChecker, UpdateStatus,
};

pub struct CadernoApp {
    pub library: LibraryViewModel,
    pub active_notebook: Option<NotebookViewModel>,
    active_stroke: Option<(PageNumber, Vec<StrokePoint>)>,
    active_shape: Option<ActiveShapeDrag>,
    active_sel_drag: Option<ActiveSelectionDrag>,
    active_move_drag: Option<ActiveMoveDrag>,
    active_text_transform: Option<ActiveTextTransform>,
    inline_edit: Option<InlineTextEdit>,
    last_focused_page: Option<PageNumber>,
    page_jump_input: String,
    system_fonts: Vec<String>,
    selected_font: String,
    selected_text_size: f32,
    text_bold: bool,
    text_underline: bool,
    text_strikethrough: bool,
    pen_color: ColorRgba,
    pen_width: f32,
    eraser_radius: f32,
    eraser_mode: EraserMode,
    shape_kind: ShapeKind,
    active_tab: RibbonTab,
    cover_draft: CoverEditorDraft,
    info_modal: Option<NotebookInfoModal>,
    cover_textures: HashMap<PathBuf, egui::TextureHandle>,
    paper_texture_cache: Option<((u8, u8, u8, u8), egui::TextureHandle)>,
    book_open_animation_enabled: bool,
    opening_origin_rect: Option<egui::Rect>,
    settings_error: Option<String>,
    updater: UpdateChecker,
}

impl CadernoApp {
    fn seed_initial_notebooks(library: &mut LibraryViewModel) {
        if !library.summaries().is_empty() {
            return;
        }
        let _ = library.dispatch(LibraryCommand::CreateNotebook {
            title: "Caderno de Notas".into(),
            group: None,
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(46, 86, 122),
            },
            paper_pattern: PaperPattern::Ruled,
            paper_age: 0.45,
        });
        let _ = library.dispatch(LibraryCommand::CreateNotebook {
            title: "Diário de Projetos".into(),
            group: Some("Rascunhos".into()),
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(138, 68, 52),
            },
            paper_pattern: PaperPattern::DotGrid,
            paper_age: 0.65,
        });
    }

    pub fn new(ctx: &egui::Context) -> Self {
        let store: Arc<dyn NotebookStore> =
            match JsonFileNotebookStore::new(JsonFileNotebookStore::configured_data_dir()) {
                Ok(disk) => Arc::new(disk),
                Err(_) => Arc::new(InMemoryNotebookStore::default()),
            };
        Self::with_store(ctx, store)
    }

    pub fn with_store(ctx: &egui::Context, store: Arc<dyn NotebookStore>) -> Self {
        let system_fonts = register_system_fonts(ctx);
        let selected_font = system_fonts
            .first()
            .cloned()
            .unwrap_or_else(|| "Padrão (Proporcional)".to_string());

        let mut library = LibraryViewModel::new(store).expect("store initialization");
        Self::seed_initial_notebooks(&mut library);

        Self {
            library,
            active_notebook: None,
            active_stroke: None,
            active_shape: None,
            active_sel_drag: None,
            active_move_drag: None,
            active_text_transform: None,
            inline_edit: None,
            last_focused_page: None,
            page_jump_input: "1".to_string(),
            system_fonts,
            selected_font,
            selected_text_size: 16.0,
            text_bold: false,
            text_underline: false,
            text_strikethrough: false,
            pen_color: ColorRgba::rgb(28, 42, 68),
            pen_width: 2.2,
            eraser_radius: 14.0,
            eraser_mode: EraserMode::WholeStroke,
            shape_kind: ShapeKind::Line,
            active_tab: RibbonTab::Write,
            cover_draft: CoverEditorDraft::default(),
            info_modal: None,
            cover_textures: HashMap::new(),
            paper_texture_cache: None,
            book_open_animation_enabled: true,
            opening_origin_rect: None,
            settings_error: None,
            updater: UpdateChecker::new(),
        }
    }

    fn reload_library_from_config(&mut self) {
        self.active_notebook = None;
        self.inline_edit = None;
        let dir = JsonFileNotebookStore::configured_data_dir();
        let store: Arc<dyn NotebookStore> = match JsonFileNotebookStore::new(dir) {
            Ok(disk) => Arc::new(disk),
            Err(err) => {
                self.settings_error = Some(format!("Não foi possível abrir a pasta: {err:?}"));
                return;
            }
        };
        match LibraryViewModel::new(store) {
            Ok(mut library) => {
                Self::seed_initial_notebooks(&mut library);
                self.library = library;
                self.settings_error = None;
            }
            Err(err) => {
                self.settings_error = Some(format!("Não foi possível carregar os cadernos: {err:?}"));
            }
        }
    }

    fn load_cover_texture(
        ctx: &egui::Context,
        cache: &mut HashMap<PathBuf, egui::TextureHandle>,
        path: &PathBuf,
    ) -> Option<egui::TextureHandle> {
        if path.as_os_str().is_empty() {
            return None;
        }
        if let Some(tex) = cache.get(path) {
            return Some(tex.clone());
        }
        let img = image::open(path).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture(
            format!("cover_{}", path.display()),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        cache.insert(path.clone(), tex.clone());
        Some(tex)
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.cover_draft.open
            || self.info_modal.is_some()
            || self.inline_edit.is_some()
            || ctx.wants_keyboard_input()
        {
            return;
        }
        let Some(vm) = self.active_notebook.as_mut() else {
            return;
        };

        let (
            ctrl_s,
            ctrl_z,
            ctrl_shift_z,
            ctrl_a,
            del,
            left,
            right,
            key_c,
            key_b,
            key_t,
            key_f,
            key_s,
            key_l,
            key_m,
        ) = ctx.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            let no_mod = !ctrl && !i.modifiers.alt;
            (
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                no_mod && i.key_pressed(egui::Key::C),
                no_mod && i.key_pressed(egui::Key::B),
                no_mod && i.key_pressed(egui::Key::T),
                no_mod && i.key_pressed(egui::Key::F),
                no_mod && i.key_pressed(egui::Key::S),
                no_mod && i.key_pressed(egui::Key::L),
                no_mod && i.key_pressed(egui::Key::M),
            )
        });

        if ctrl_s {
            let _ = vm.dispatch(NotebookCommand::Save);
        } else if ctrl_shift_z {
            let _ = vm.dispatch(NotebookCommand::Redo);
        } else if ctrl_z {
            let _ = vm.dispatch(NotebookCommand::Undo);
        } else if ctrl_a {
            let target_page = self
                .last_focused_page
                .unwrap_or_else(|| vm.active_spread().0);
            let _ = vm.dispatch(NotebookCommand::SelectAllOnPage(target_page));
        } else if del {
            let _ = vm.dispatch(NotebookCommand::DeleteSelection);
        } else if left {
            let _ = vm.dispatch(NotebookCommand::PreviousSpread);
        } else if right {
            let _ = vm.dispatch(NotebookCommand::NextSpread);
        } else if key_c {
            self.active_tab = RibbonTab::Write;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                color: self.pen_color,
                width: self.pen_width,
            }));
        } else if key_b {
            self.active_tab = RibbonTab::Write;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
                radius: self.eraser_radius,
                mode: self.eraser_mode,
            }));
        } else if key_t {
            self.active_tab = RibbonTab::Write;
            let tool = build_text_tool(
                self.selected_text_size,
                self.pen_color,
                &self.selected_font,
                self.text_bold,
                self.text_underline,
                self.text_strikethrough,
            );
            let _ = vm.dispatch(NotebookCommand::SelectTool(tool));
        } else if key_f {
            self.active_tab = RibbonTab::Write;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Shape {
                kind: self.shape_kind,
                color: self.pen_color,
                width: self.pen_width,
            }));
        } else if key_s {
            self.active_tab = RibbonTab::Selection;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::RectSelect));
        } else if key_l {
            self.active_tab = RibbonTab::Selection;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::LassoSelect));
        } else if key_m {
            self.active_tab = RibbonTab::Selection;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Move));
        }
    }

    fn request_close_notebook(&mut self) {
        self.inline_edit = None;
        if let Some(vm) = self.active_notebook.as_mut() {
            let _ = vm.dispatch(NotebookCommand::Save);
            if self.book_open_animation_enabled {
                let _ = vm.dispatch(NotebookCommand::StartClosing);
                return;
            }
        }
        if let Some(closed) = self.active_notebook.take() {
            self.library.sync_notebook(closed.notebook().clone());
        }
    }

    fn draw_top_menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Ficheiro", |ui| {
                    if ui.button("➕ Novo Caderno...").clicked() {
                        self.cover_draft = CoverEditorDraft {
                            open: true,
                            ..Default::default()
                        };
                        ui.close_menu();
                    }
                    if let Some(vm) = self.active_notebook.as_mut() {
                        if ui.button("💾 Guardar (Ctrl+S)").clicked() {
                            let _ = vm.dispatch(NotebookCommand::Save);
                            ui.close_menu();
                        }
                        if ui.button("← Voltar à Estante").clicked() {
                            ui.close_menu();
                            self.request_close_notebook();
                        }
                    }
                });

                ui.menu_button("Editar", |ui| {
                    let can_undo = self.active_notebook.as_ref().is_some_and(|v| v.can_undo());
                    let can_redo = self.active_notebook.as_ref().is_some_and(|v| v.can_redo());
                    if ui
                        .add_enabled(can_undo, egui::Button::new("↩ Desfazer (Ctrl+Z)"))
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_mut() {
                            let _ = vm.dispatch(NotebookCommand::Undo);
                        }
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(can_redo, egui::Button::new("↪ Refazer (Ctrl+Shift+Z)"))
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_mut() {
                            let _ = vm.dispatch(NotebookCommand::Redo);
                        }
                        ui.close_menu();
                    }
                });

                ui.menu_button("Definições", |ui| {
                    ui.checkbox(
                        &mut self.book_open_animation_enabled,
                        "Animar abrir/fechar caderno",
                    );
                    ui.separator();
                    let current_dir = JsonFileNotebookStore::configured_data_dir();
                    ui.label(format!("Pasta dos cadernos: {}", current_dir.display()));
                    if ui.button("📁 Alterar pasta dos cadernos...").clicked() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Escolher pasta dos cadernos")
                            .set_directory(&current_dir)
                            .pick_folder()
                        {
                            let mut cfg = AppConfig::load();
                            cfg.notebooks_dir = Some(folder);
                            match cfg.save() {
                                Ok(()) => {
                                    self.reload_library_from_config();
                                    ui.close_menu();
                                }
                                Err(err) => {
                                    self.settings_error =
                                        Some(format!("Falha ao guardar configuração: {err:?}"));
                                }
                            }
                        }
                    }
                    if let Some(err) = &self.settings_error {
                        ui.colored_label(egui::Color32::from_rgb(235, 120, 120), err);
                    }
                    ui.separator();
                    if ui.button("🔄 Procurar atualizações").clicked() {
                        self.updater.start_check();
                        ui.close_menu();
                    }
                    ui.weak(format!("Versão atual: v{}", current_app_version()));
                });
            });
        });

        match self.updater.status.clone() {
            UpdateStatus::Downloading(info) => {
                egui::TopBottomPanel::top("update_banner").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "⬇ A transferir nova versão {} em segundo plano...",
                                info.latest_version
                            ))
                            .strong()
                            .color(egui::Color32::from_rgb(245, 214, 148)),
                        );
                        if ui.button("Ocultar").clicked() {
                            self.updater.dismiss();
                        }
                    });
                });
            }
            UpdateStatus::ReadyToRestart { info, staged_exe } => {
                egui::TopBottomPanel::top("update_banner").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "🚀 Nova atualização {} pronta a aplicar (atual: v{})",
                                info.latest_version,
                                current_app_version()
                            ))
                            .strong()
                            .color(egui::Color32::from_rgb(160, 235, 175)),
                        );
                        if ui.button("Reiniciar e Atualizar").clicked() {
                            if let Err(err) =
                                apply_update_and_restart(&staged_exe, &info.latest_version)
                            {
                                self.updater.status = UpdateStatus::Error(err);
                            }
                        }
                        if ui.button("Mais tarde").clicked() {
                            self.updater.dismiss();
                        }
                    });
                });
            }
            UpdateStatus::Available(info) => {
                egui::TopBottomPanel::top("update_banner").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "🚀 Nova atualização disponível: {} (atual: v{})",
                                info.latest_version,
                                current_app_version()
                            ))
                            .strong()
                            .color(egui::Color32::from_rgb(245, 214, 148)),
                        );
                        if ui.button("Abrir Release").clicked() {
                            open_url_in_browser(&info.release_url);
                        }
                        if ui.button("Mais tarde").clicked() {
                            self.updater.dismiss();
                        }
                    });
                });
            }
            _ => {}
        }
    }
}

impl eframe::App for CadernoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.updater.poll();
        self.handle_keyboard_shortcuts(ctx);
        self.draw_top_menu_bar(ctx);
        draw_cover_editor_modal(ctx, &mut self.library, &mut self.cover_draft);
        draw_info_modal(ctx, &mut self.library, &mut self.info_modal);

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.active_notebook.is_some() {
                let last_focused = self.last_focused_page;
                let active_inline = self.inline_edit.as_ref().map(|e| (e.page, e.id));
                let mut view = NotebookViewContext {
                    active_notebook: &mut self.active_notebook,
                    active_stroke: &mut self.active_stroke,
                    active_shape: &mut self.active_shape,
                    active_sel_drag: &mut self.active_sel_drag,
                    active_move_drag: &mut self.active_move_drag,
                    active_text_transform: &mut self.active_text_transform,
                    inline_edit: &mut self.inline_edit,
                    last_focused_page: &mut self.last_focused_page,
                    opening_origin_rect: &mut self.opening_origin_rect,
                    ribbon: RibbonState {
                        active_tab: &mut self.active_tab,
                        pen_color: &mut self.pen_color,
                        pen_width: &mut self.pen_width,
                        eraser_radius: &mut self.eraser_radius,
                        eraser_mode: &mut self.eraser_mode,
                        shape_kind: &mut self.shape_kind,
                        system_fonts: &self.system_fonts,
                        selected_font: &mut self.selected_font,
                        selected_text_size: &mut self.selected_text_size,
                        text_bold: &mut self.text_bold,
                        text_underline: &mut self.text_underline,
                        text_strikethrough: &mut self.text_strikethrough,
                        page_jump_input: &mut self.page_jump_input,
                        last_focused_page: last_focused,
                        active_inline_edit: active_inline,
                    },
                };
                let paper_cache = &mut self.paper_texture_cache;
                let mut get_tex = |ctx: &egui::Context, paper: &PaperStyle| -> egui::TextureHandle {
                    let base = paper.effective_base_color();
                    let q_noise = (paper.paper_noise.clamp(0.0, 1.0) * 50.0).round() as u8;
                    let key = (base.r, base.g, base.b, q_noise);
                    if let Some((cached_key, tex)) = paper_cache.as_ref() {
                        if *cached_key == key {
                            return tex.clone();
                        }
                    }
                    let img = generate_paper_texture_image(base, paper.paper_noise);
                    let tex = ctx.load_texture(
                        "procedural_paper_texture",
                        img,
                        egui::TextureOptions::LINEAR_REPEAT,
                    );
                    *paper_cache = Some((key, tex.clone()));
                    tex
                };
                let res = draw_notebook_view(ctx, ui, &mut view, &mut get_tex);
                if let Some(closed) = res.closed_notebook {
                    self.library.sync_notebook(closed);
                }
                if res.trigger_close {
                    self.request_close_notebook();
                }
            } else {
                let mut state = BookshelfState {
                    library: &mut self.library,
                    cover_draft: &mut self.cover_draft,
                    info_modal: &mut self.info_modal,
                    cover_textures: &mut self.cover_textures,
                };
                if let BookshelfAction::OpenNotebook { id, origin_rect } =
                    draw_bookshelf(ctx, ui, &mut state, &mut Self::load_cover_texture)
                {
                    if let Ok(vm) = self
                        .library
                        .open_notebook_with_animation(&id, self.book_open_animation_enabled)
                    {
                        self.page_jump_input = vm.notebook().last_edited_page.get().to_string();
                        self.last_focused_page = Some(vm.active_spread().0);
                        self.opening_origin_rect = Some(origin_rect);
                        self.active_notebook = Some(vm);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book_renderer::to_egui_color;
    use crate::cover_editor::CoverKindChoice;
    use core_model::{Stroke, StrokeId};

    fn test_app(ctx: &egui::Context) -> CadernoApp {
        let store = Arc::new(InMemoryNotebookStore::default());
        CadernoApp::with_store(ctx, store)
    }

    #[test]
    fn app_initializes_with_bookshelf_and_converts_colors() {
        let ctx = egui::Context::default();
        let app = test_app(&ctx);
        assert!(app.active_notebook.is_none());
        assert_eq!(app.library.summaries().len(), 2);

        let converted = to_egui_color(ColorRgba::rgba(10, 20, 30, 40));
        assert_eq!(
            converted,
            egui::Color32::from_rgba_unmultiplied(10, 20, 30, 40)
        );
    }

    #[test]
    fn opening_notebook_from_library_sets_active_spread() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx);
        let first_id = app.library.summaries()[0].id.clone();
        let vm = app.library.open_notebook(&first_id).unwrap();
        app.active_notebook = Some(vm);

        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(
            active.active_spread(),
            (PageNumber::new(1).unwrap(), PageNumber::new(2).unwrap())
        );
    }

    #[test]
    fn cover_editor_draft_builds_drawing_and_image_covers() {
        let mut draft = CoverEditorDraft::default();
        draft.kind = CoverKindChoice::Drawing;
        draft.drawing_strokes.push(Stroke {
            id: StrokeId(1),
            color: ColorRgba::rgb(255, 255, 255),
            width: 2.0,
            smooth: true,
            points: vec![StrokePoint {
                x: 10.0,
                y: 10.0,
                pressure: 1.0,
            }],
        });
        assert!(matches!(
            draft.build_cover_style(),
            CoverStyle::CustomDrawing { .. }
        ));

        draft.kind = CoverKindChoice::Image;
        draft.image_path = "C:\\temp\\capa.png".to_string();
        assert!(matches!(draft.build_cover_style(), CoverStyle::Image { .. }));
    }
}
