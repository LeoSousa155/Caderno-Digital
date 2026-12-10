mod book_renderer;
mod fonts;
mod textures;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use core_model::{
    ColorRgba, CoverStyle, InMemoryNotebookStore, JsonFileNotebookStore, NotebookId,
    NotebookStore, PageNumber, PaperPattern, PaperStyle, Stroke, StrokeId, StrokePoint,
};
use core_vm::{
    smooth_stroke_points, BookAnimationState, LibraryCommand, LibraryViewModel, NotebookCommand,
    NotebookSummary, NotebookViewModel, ToolKind,
};
use eframe::egui;

use book_renderer::{
    draw_book_backdrop_and_stack, draw_center_fold_shadow, draw_page_in_rect,
    draw_page_turn_overlay, to_egui_color, ActiveSelectionDrag, InlineTextEdit,
};
use fonts::register_system_fonts;
use textures::{
    draw_bookshelf_wood_background, draw_wooden_desk_background, generate_paper_texture_image,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Caderno Digital")
            .with_inner_size([1280.0, 840.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Caderno Digital",
        options,
        Box::new(|cc| Ok(Box::new(CadernoApp::new(&cc.egui_ctx)))),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RibbonTab {
    Write,
    Selection,
    PaperVisual,
    Navigation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoverKindChoice {
    Solid,
    Drawing,
    Image,
}

struct CoverEditorDraft {
    open: bool,
    editing_id: Option<NotebookId>,
    title: String,
    kind: CoverKindChoice,
    base_color: [u8; 3],
    drawing_strokes: Vec<Stroke>,
    active_cover_stroke: Option<Vec<StrokePoint>>,
    drawing_pen_color: [u8; 3],
    image_path: String,
    paper_pattern: PaperPattern,
    paper_age: f32,
    next_stroke_id: u64,
}

impl Default for CoverEditorDraft {
    fn default() -> Self {
        Self {
            open: false,
            editing_id: None,
            title: "Novo Caderno".to_string(),
            kind: CoverKindChoice::Solid,
            base_color: [46, 86, 122],
            drawing_strokes: Vec::new(),
            active_cover_stroke: None,
            drawing_pen_color: [245, 232, 199],
            image_path: String::new(),
            paper_pattern: PaperPattern::Ruled,
            paper_age: 0.45,
            next_stroke_id: 1,
        }
    }
}

impl CoverEditorDraft {
    fn from_summary(summary: &NotebookSummary) -> Self {
        let mut draft = Self {
            open: true,
            editing_id: Some(summary.id.clone()),
            title: summary.title.clone(),
            paper_pattern: summary.paper_pattern,
            ..Default::default()
        };
        match &summary.cover {
            CoverStyle::SolidColor { color } => {
                draft.kind = CoverKindChoice::Solid;
                draft.base_color = [color.r, color.g, color.b];
            }
            CoverStyle::CustomDrawing {
                background,
                strokes,
            } => {
                draft.kind = CoverKindChoice::Drawing;
                draft.base_color = [background.r, background.g, background.b];
                draft.drawing_strokes = strokes.clone();
                draft.next_stroke_id = strokes.iter().map(|s| s.id.0).max().unwrap_or(0) + 1;
            }
            CoverStyle::Image {
                path,
                fallback_color,
            } => {
                draft.kind = CoverKindChoice::Image;
                draft.base_color = [fallback_color.r, fallback_color.g, fallback_color.b];
                draft.image_path = path.to_string_lossy().to_string();
            }
        }
        draft
    }

    fn build_cover_style(&self) -> CoverStyle {
        let [r, g, b] = self.base_color;
        let bg = ColorRgba::rgb(r, g, b);
        match self.kind {
            CoverKindChoice::Solid => CoverStyle::SolidColor { color: bg },
            CoverKindChoice::Drawing => CoverStyle::CustomDrawing {
                background: bg,
                strokes: self.drawing_strokes.clone(),
            },
            CoverKindChoice::Image => CoverStyle::Image {
                path: PathBuf::from(self.image_path.trim()),
                fallback_color: bg,
            },
        }
    }
}

struct NotebookInfoModal {
    open: bool,
    id: NotebookId,
    title: String,
    pattern: PaperPattern,
    page_count: usize,
    last_edited_page: PageNumber,
    description: String,
}

struct CadernoApp {
    library: LibraryViewModel,
    active_notebook: Option<NotebookViewModel>,
    active_stroke: Option<(PageNumber, Vec<StrokePoint>)>,
    active_sel_drag: Option<ActiveSelectionDrag>,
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
    active_tab: RibbonTab,
    cover_draft: CoverEditorDraft,
    info_modal: Option<NotebookInfoModal>,
    cover_textures: HashMap<PathBuf, egui::TextureHandle>,
    paper_texture_cache: Option<((u8, u8, u8, u8), egui::TextureHandle)>,
    book_open_animation_enabled: bool,
    opening_origin_rect: Option<egui::Rect>,
}

impl CadernoApp {
    fn new(ctx: &egui::Context) -> Self {
        let store: Arc<dyn NotebookStore> =
            match JsonFileNotebookStore::new(JsonFileNotebookStore::default_data_dir()) {
                Ok(disk) => Arc::new(disk),
                Err(_) => Arc::new(InMemoryNotebookStore::default()),
            };
        Self::with_store(ctx, store)
    }

    fn with_store(ctx: &egui::Context, store: Arc<dyn NotebookStore>) -> Self {
        let system_fonts = register_system_fonts(ctx);
        let selected_font = system_fonts
            .first()
            .cloned()
            .unwrap_or_else(|| "Padrão (Proporcional)".to_string());

        let mut library = LibraryViewModel::new(store).expect("store initialization");
        if library.summaries().is_empty() {
            let _ = library.dispatch(LibraryCommand::CreateNotebook {
                title: "Caderno de Notas".into(),
                cover: CoverStyle::SolidColor {
                    color: ColorRgba::rgb(46, 86, 122),
                },
                paper_pattern: PaperPattern::Ruled,
                paper_age: 0.45,
            });
            let _ = library.dispatch(LibraryCommand::CreateNotebook {
                title: "Diário de Projetos".into(),
                cover: CoverStyle::SolidColor {
                    color: ColorRgba::rgb(138, 68, 52),
                },
                paper_pattern: PaperPattern::DotGrid,
                paper_age: 0.65,
            });
        }

        Self {
            library,
            active_notebook: None,
            active_stroke: None,
            active_sel_drag: None,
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
            active_tab: RibbonTab::Write,
            cover_draft: CoverEditorDraft::default(),
            info_modal: None,
            cover_textures: HashMap::new(),
            paper_texture_cache: None,
            book_open_animation_enabled: true,
            opening_origin_rect: None,
        }
    }

    fn pattern_label(pattern: PaperPattern) -> &'static str {
        match pattern {
            PaperPattern::Ruled => "Pautado",
            PaperPattern::Grid => "Quadriculado",
            PaperPattern::DotGrid => "Pontilhado",
            PaperPattern::Blank => "Em branco",
        }
    }

    fn cover_color(cover: &CoverStyle) -> ColorRgba {
        match cover {
            CoverStyle::SolidColor { color } => *color,
            CoverStyle::CustomDrawing { background, .. } => *background,
            CoverStyle::Image { fallback_color, .. } => *fallback_color,
        }
    }

    fn get_or_load_cover_texture(
        &mut self,
        ctx: &egui::Context,
        path: &PathBuf,
    ) -> Option<egui::TextureHandle> {
        if path.as_os_str().is_empty() {
            return None;
        }
        if let Some(tex) = self.cover_textures.get(path) {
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
        self.cover_textures.insert(path.clone(), tex.clone());
        Some(tex)
    }

    fn get_or_build_paper_texture(
        &mut self,
        ctx: &egui::Context,
        paper: &PaperStyle,
    ) -> egui::TextureHandle {
        let base = paper.effective_base_color();
        let q_noise = (paper.paper_noise.clamp(0.0, 1.0) * 50.0).round() as u8;
        let key = (base.r, base.g, base.b, q_noise);
        if let Some((cached_key, tex)) = &self.paper_texture_cache {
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
        self.paper_texture_cache = Some((key, tex.clone()));
        tex
    }

    fn build_text_tool(
        font_size: f32,
        color: ColorRgba,
        font_family: &str,
        bold: bool,
        underline: bool,
        strikethrough: bool,
    ) -> ToolKind {
        ToolKind::Text {
            font_size,
            color,
            font_family: Some(font_family.to_string()),
            bold,
            underline,
            strikethrough,
        }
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

        let (ctrl_s, ctrl_z, ctrl_shift_z, ctrl_a, del, left, right) = ctx.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            (
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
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
                });
            });
        });
    }

    fn draw_info_modal(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.info_modal.take() else {
            return;
        };
        let mut open = modal.open;
        let mut save = false;
        let mut close = false;

        egui::Window::new("Informações do Caderno")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.strong(&modal.title);
                ui.separator();
                ui.label(format!("Tipo de marcação: {}", Self::pattern_label(modal.pattern)));
                ui.label(format!("Total de páginas: {}", modal.page_count));
                ui.label(format!("Última página editada: {}", modal.last_edited_page.get()));
                ui.add_space(6.0);
                ui.label("Descrição:");
                ui.add(
                    egui::TextEdit::multiline(&mut modal.description)
                        .desired_rows(3)
                        .desired_width(280.0),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Guardar").clicked() {
                        save = true;
                    }
                    if ui.button("Fechar").clicked() {
                        close = true;
                    }
                });
            });

        if save {
            let _ = self.library.dispatch(LibraryCommand::UpdateNotebookInfo {
                id: modal.id,
                description: modal.description,
            });
        } else if !close && open {
            self.info_modal = Some(modal);
        }
    }

    fn draw_cover_editor_modal(&mut self, ctx: &egui::Context) {
        if !self.cover_draft.open {
            return;
        }

        let is_editing = self.cover_draft.editing_id.is_some();
        let window_title = if is_editing {
            "Editar Caderno e Capa"
        } else {
            "Criar Novo Caderno"
        };

        let mut open = self.cover_draft.open;
        let mut submit = false;
        let mut cancel = false;

        egui::Window::new(window_title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Nome:");
                    ui.text_edit_singleline(&mut self.cover_draft.title);
                });

                ui.horizontal(|ui| {
                    ui.label("Tipo de capa:");
                    ui.selectable_value(
                        &mut self.cover_draft.kind,
                        CoverKindChoice::Solid,
                        "Cor sólida",
                    );
                    ui.selectable_value(
                        &mut self.cover_draft.kind,
                        CoverKindChoice::Drawing,
                        "Desenho",
                    );
                    ui.selectable_value(
                        &mut self.cover_draft.kind,
                        CoverKindChoice::Image,
                        "Imagem",
                    );
                });

                ui.horizontal(|ui| {
                    ui.label("Cor base:");
                    ui.color_edit_button_srgb(&mut self.cover_draft.base_color);
                });

                match self.cover_draft.kind {
                    CoverKindChoice::Solid => {}
                    CoverKindChoice::Drawing => {
                        ui.horizontal(|ui| {
                            ui.label("Cor do traço:");
                            ui.color_edit_button_srgb(&mut self.cover_draft.drawing_pen_color);
                            if ui.button("Limpar").clicked() {
                                self.cover_draft.drawing_strokes.clear();
                            }
                        });
                        let (canvas_rect, _) = ui.allocate_exact_size(
                            egui::vec2(156.0, 216.0),
                            egui::Sense::click_and_drag(),
                        );
                        let painter = ui.painter_at(canvas_rect);
                        let [r, g, b] = self.cover_draft.base_color;
                        painter.rect_filled(canvas_rect, 8.0, egui::Color32::from_rgb(r, g, b));

                        for stroke in &self.cover_draft.drawing_strokes {
                            let pts: Vec<egui::Pos2> = smooth_stroke_points(&stroke.points, 4)
                                .into_iter()
                                .map(|(px, py)| {
                                    egui::pos2(canvas_rect.left() + px, canvas_rect.top() + py)
                                })
                                .collect();
                            if pts.len() >= 2 {
                                painter.add(egui::Shape::line(
                                    pts,
                                    egui::Stroke::new(stroke.width, to_egui_color(stroke.color)),
                                ));
                            }
                        }

                        let (pressed, down, released, pos) = ui.input(|i| {
                            (
                                i.pointer.primary_pressed(),
                                i.pointer.primary_down(),
                                i.pointer.primary_released(),
                                i.pointer.latest_pos(),
                            )
                        });
                        if let Some(p) = pos.filter(|p| canvas_rect.contains(*p)) {
                            let local = StrokePoint {
                                x: p.x - canvas_rect.left(),
                                y: p.y - canvas_rect.top(),
                                pressure: 1.0,
                            };
                            if pressed {
                                self.cover_draft.active_cover_stroke = Some(vec![local]);
                            } else if down {
                                if let Some(pts) = self.cover_draft.active_cover_stroke.as_mut() {
                                    pts.push(local);
                                }
                            }
                        }
                        if let Some(pts) = self.cover_draft.active_cover_stroke.as_ref() {
                            if pts.len() >= 2 {
                                let [pr, pg, pb] = self.cover_draft.drawing_pen_color;
                                let screen_pts: Vec<egui::Pos2> = smooth_stroke_points(pts, 4)
                                    .into_iter()
                                    .map(|(px, py)| {
                                        egui::pos2(canvas_rect.left() + px, canvas_rect.top() + py)
                                    })
                                    .collect();
                                painter.add(egui::Shape::line(
                                    screen_pts,
                                    egui::Stroke::new(2.5, egui::Color32::from_rgb(pr, pg, pb)),
                                ));
                            }
                        }
                        if released {
                            if let Some(pts) = self.cover_draft.active_cover_stroke.take() {
                                if !pts.is_empty() {
                                    let [pr, pg, pb] = self.cover_draft.drawing_pen_color;
                                    let id = StrokeId(self.cover_draft.next_stroke_id);
                                    self.cover_draft.next_stroke_id += 1;
                                    self.cover_draft.drawing_strokes.push(Stroke {
                                        id,
                                        color: ColorRgba::rgb(pr, pg, pb),
                                        width: 2.5,
                                        points: pts,
                                    });
                                }
                            }
                        }
                    }
                    CoverKindChoice::Image => {
                        ui.horizontal(|ui| {
                            if ui.button("🖼 Inserir Imagem...").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Imagens", &["png", "jpg", "jpeg"])
                                    .pick_file()
                                {
                                    self.cover_draft.image_path =
                                        path.to_string_lossy().to_string();
                                }
                            }
                            if !self.cover_draft.image_path.is_empty() {
                                let name = PathBuf::from(&self.cover_draft.image_path)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                ui.label(name);
                            } else {
                                ui.weak("Nenhuma imagem selecionada");
                            }
                        });
                    }
                }

                if !is_editing {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Tipo de papel:");
                        egui::ComboBox::from_id_salt("new_nb_pattern")
                            .selected_text(Self::pattern_label(self.cover_draft.paper_pattern))
                            .show_ui(ui, |ui| {
                                for pat in [
                                    PaperPattern::Ruled,
                                    PaperPattern::Grid,
                                    PaperPattern::DotGrid,
                                    PaperPattern::Blank,
                                ] {
                                    ui.selectable_value(
                                        &mut self.cover_draft.paper_pattern,
                                        pat,
                                        Self::pattern_label(pat),
                                    );
                                }
                            });
                    });
                    ui.add(
                        egui::Slider::new(&mut self.cover_draft.paper_age, 0.0..=1.0)
                            .text("Idade do papel"),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let btn_label = if is_editing {
                        "Guardar Alterações"
                    } else {
                        "Criar Caderno"
                    };
                    if ui.button(btn_label).clicked() {
                        submit = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });

        if submit {
            let title = if self.cover_draft.title.trim().is_empty() {
                "Caderno Sem Título".to_string()
            } else {
                self.cover_draft.title.trim().to_string()
            };
            let cover = self.cover_draft.build_cover_style();
            if let Some(id) = self.cover_draft.editing_id.clone() {
                let _ = self.library.dispatch(LibraryCommand::UpdateNotebookMeta {
                    id,
                    title,
                    cover,
                });
            } else {
                let _ = self.library.dispatch(LibraryCommand::CreateNotebook {
                    title,
                    cover,
                    paper_pattern: self.cover_draft.paper_pattern,
                    paper_age: self.cover_draft.paper_age,
                });
            }
            self.cover_draft = CoverEditorDraft::default();
        } else if cancel || !open {
            self.cover_draft.open = false;
        }
    }

    fn draw_bookshelf(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        draw_bookshelf_wood_background(ui.painter(), ui.max_rect());

        ui.horizontal(|ui| {
            ui.heading(
                egui::RichText::new("Estante de Cadernos")
                    .color(egui::Color32::from_rgb(245, 234, 214)),
            );
            ui.add_space(16.0);
            ui.label("🔍");
            ui.add(
                egui::TextEdit::singleline(&mut self.library.search_query)
                    .hint_text("Pesquisar por nome...")
                    .desired_width(220.0),
            );
            ui.toggle_value(&mut self.library.reorder_mode, "↕ Editar Ordem");
        });
        ui.add_space(18.0);

        let summaries = self.library.filtered_summaries();
        let mut pending_open: Option<(NotebookId, egui::Rect)> = None;
        let mut pending_cmd: Option<LibraryCommand> = None;
        let mut pending_edit: Option<NotebookSummary> = None;
        let mut pending_info: Option<NotebookSummary> = None;

        let mut loaded_textures: HashMap<PathBuf, egui::TextureHandle> = HashMap::new();
        for s in &summaries {
            if let CoverStyle::Image { path, .. } = &s.cover {
                if let Some(tex) = self.get_or_load_cover_texture(ctx, path) {
                    loaded_textures.insert(path.clone(), tex);
                }
            }
        }

        ui.horizontal_wrapped(|ui| {
            for summary in &summaries {
                self.draw_bookshelf_card(
                    ui,
                    summary,
                    &loaded_textures,
                    &mut pending_open,
                    &mut pending_cmd,
                    &mut pending_edit,
                    &mut pending_info,
                );
                ui.add_space(20.0);
            }

            // Card vazio com sinal + para criar novo caderno
            ui.vertical(|ui| {
                let (plus_rect, plus_resp) =
                    ui.allocate_exact_size(egui::vec2(156.0, 216.0), egui::Sense::click());
                let stroke_col = if plus_resp.hovered() {
                    egui::Color32::from_rgb(245, 214, 148)
                } else {
                    egui::Color32::from_rgb(210, 195, 170)
                };
                ui.painter().rect_filled(
                    plus_rect,
                    8.0,
                    egui::Color32::from_rgba_unmultiplied(255, 248, 232, 18),
                );
                ui.painter().rect_stroke(
                    plus_rect,
                    8.0,
                    egui::Stroke::new(2.0, stroke_col),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    plus_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(44.0),
                    stroke_col,
                );
                ui.add_space(4.0);
                ui.allocate_ui(egui::vec2(156.0, 22.0), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new("Novo Caderno")
                                .color(egui::Color32::from_rgb(235, 224, 204)),
                        );
                    });
                });
                if plus_resp.clicked() {
                    self.cover_draft = CoverEditorDraft {
                        open: true,
                        ..Default::default()
                    };
                }
            });
        });

        if let Some(summary) = pending_edit {
            self.cover_draft = CoverEditorDraft::from_summary(&summary);
        }
        if let Some(summary) = pending_info {
            self.info_modal = Some(NotebookInfoModal {
                open: true,
                id: summary.id,
                title: summary.title,
                pattern: summary.paper_pattern,
                page_count: summary.page_count,
                last_edited_page: summary.last_edited_page,
                description: summary.description,
            });
        }
        if let Some(cmd) = pending_cmd {
            let _ = self.library.dispatch(cmd);
        }
        if let Some((id, card_rect)) = pending_open {
            if let Ok(vm) = self
                .library
                .open_notebook_with_animation(&id, self.book_open_animation_enabled)
            {
                self.page_jump_input = vm.notebook().last_edited_page.get().to_string();
                self.last_focused_page = Some(vm.active_spread().0);
                self.opening_origin_rect = Some(card_rect);
                self.active_notebook = Some(vm);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bookshelf_card(
        &self,
        ui: &mut egui::Ui,
        summary: &NotebookSummary,
        textures: &HashMap<PathBuf, egui::TextureHandle>,
        pending_open: &mut Option<(NotebookId, egui::Rect)>,
        pending_cmd: &mut Option<LibraryCommand>,
        pending_edit: &mut Option<NotebookSummary>,
        pending_info: &mut Option<NotebookSummary>,
    ) {
        let cover_color = to_egui_color(Self::cover_color(&summary.cover));

        ui.vertical(|ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(156.0, 216.0), egui::Sense::click());

            // Sombra na prateleira
            ui.painter().rect_filled(
                rect.translate(egui::vec2(4.0, 5.0)),
                8.0,
                egui::Color32::from_black_alpha(95),
            );
            ui.painter().rect_filled(rect, 8.0, cover_color);

            match &summary.cover {
                CoverStyle::Image { path, .. } => {
                    if let Some(tex) = textures.get(path) {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                }
                CoverStyle::CustomDrawing { strokes, .. } => {
                    for stroke in strokes {
                        let pts: Vec<egui::Pos2> = smooth_stroke_points(&stroke.points, 4)
                            .into_iter()
                            .map(|(px, py)| egui::pos2(rect.left() + px, rect.top() + py))
                            .collect();
                        if pts.len() >= 2 {
                            ui.painter().add(egui::Shape::line(
                                pts,
                                egui::Stroke::new(stroke.width, to_egui_color(stroke.color)),
                            ));
                        }
                    }
                }
                CoverStyle::SolidColor { .. } => {}
            }

            // Lombada lateral esquerda do caderno fechado
            let spine_rect =
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 12.0, rect.bottom()));
            ui.painter()
                .rect_filled(spine_rect, 4.0, egui::Color32::from_black_alpha(55));
            ui.painter().rect_stroke(
                rect,
                8.0,
                egui::Stroke::new(2.0, egui::Color32::from_rgb(30, 24, 20)),
                egui::StrokeKind::Inside,
            );

            // Botão de 3 pontos verticais (⋮) no canto superior direito
            let menu_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 28.0, rect.top() + 6.0),
                egui::vec2(22.0, 22.0),
            );
            let mut opened_menu = false;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(menu_rect), |ui| {
                ui.menu_button("⋮", |ui| {
                    opened_menu = true;
                    if ui.button("ℹ Info").clicked() {
                        *pending_info = Some(summary.clone());
                        ui.close_menu();
                    }
                    if ui.button("✏ Editar Nome e Capa").clicked() {
                        *pending_edit = Some(summary.clone());
                        ui.close_menu();
                    }
                    if ui.button("🗑 Deletar").clicked() {
                        *pending_cmd = Some(LibraryCommand::DeleteNotebook {
                            id: summary.id.clone(),
                        });
                        ui.close_menu();
                    }
                });
            });

            // Nome do caderno por baixo da capa
            ui.add_space(4.0);
            ui.allocate_ui(egui::vec2(156.0, 22.0), |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(&summary.title)
                            .strong()
                            .color(egui::Color32::from_rgb(245, 234, 214)),
                    );
                });
            });

            if response.clicked() && !opened_menu && !self.library.reorder_mode {
                *pending_open = Some((summary.id.clone(), rect));
            }

            if self.library.reorder_mode {
                ui.horizontal(|ui| {
                    if ui.button("◀").clicked() {
                        *pending_cmd = Some(LibraryCommand::MoveNotebook {
                            id: summary.id.clone(),
                            delta: -1,
                        });
                    }
                    ui.label("Mover");
                    if ui.button("▶").clicked() {
                        *pending_cmd = Some(LibraryCommand::MoveNotebook {
                            id: summary.id.clone(),
                            delta: 1,
                        });
                    }
                });
            }
        });
    }

    fn draw_tabbed_ribbon(&mut self, ui: &mut egui::Ui) -> bool {
        let mut trigger_close = false;
        let Some(vm) = self.active_notebook.as_mut() else {
            return false;
        };

        ui.horizontal(|ui| {
            if ui.button("← Estante").clicked() {
                trigger_close = true;
            }
            ui.separator();
            ui.strong(
                egui::RichText::new(&vm.notebook().title)
                    .color(egui::Color32::from_rgb(245, 234, 214)),
            );
            ui.separator();

            ui.selectable_value(&mut self.active_tab, RibbonTab::Write, "✏ Escrita");
            ui.selectable_value(&mut self.active_tab, RibbonTab::Selection, "⬚ Seleção");
            ui.selectable_value(
                &mut self.active_tab,
                RibbonTab::PaperVisual,
                "📄 Papel & Visual",
            );
            ui.selectable_value(&mut self.active_tab, RibbonTab::Navigation, "📖 Páginas");
        });

        egui::Frame::group(ui.style()).show(ui, |ui| match self.active_tab {
            RibbonTab::Write => {
                ui.horizontal_wrapped(|ui| {
                    let is_pen = matches!(vm.active_tool(), ToolKind::Pen { .. });
                    let is_eraser = matches!(vm.active_tool(), ToolKind::Eraser { .. });
                    let is_text = matches!(vm.active_tool(), ToolKind::Text { .. });

                    // Botões apenas com ícones e tooltip ao fazer hover
                    if ui
                        .selectable_label(is_pen, "✏")
                        .on_hover_text("Caneta")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                            color: self.pen_color,
                            width: self.pen_width,
                        }));
                    }
                    if ui
                        .selectable_label(is_eraser, "🧹")
                        .on_hover_text("Borracha")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
                            radius: self.eraser_radius,
                        }));
                    }
                    if ui
                        .selectable_label(is_text, "🔤")
                        .on_hover_text("Texto")
                        .clicked()
                    {
                        let tool = Self::build_text_tool(
                            self.selected_text_size,
                            self.pen_color,
                            &self.selected_font,
                            self.text_bold,
                            self.text_underline,
                            self.text_strikethrough,
                        );
                        let _ = vm.dispatch(NotebookCommand::SelectTool(tool));
                    }

                    ui.separator();

                    // Sub-barra contextual específica da ferramenta selecionada
                    if is_pen {
                        if ui
                            .add(
                                egui::Slider::new(&mut self.pen_width, 1.0..=8.0)
                                    .text("Espessura"),
                            )
                            .changed()
                        {
                            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                                color: self.pen_color,
                                width: self.pen_width,
                            }));
                        }

                        ui.separator();
                        let mut rgb = [self.pen_color.r, self.pen_color.g, self.pen_color.b];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            self.pen_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                                color: self.pen_color,
                                width: self.pen_width,
                            }));
                        }
                        if ui
                            .button("★")
                            .on_hover_text("Adicionar cor aos favoritos")
                            .clicked()
                        {
                            let _ = vm.dispatch(NotebookCommand::AddFavoriteColor(self.pen_color));
                        }

                        let favs = vm.favorite_colors().to_vec();
                        for fav in favs {
                            let (swatch_rect, swatch_resp) = ui
                                .allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                            ui.painter()
                                .circle_filled(swatch_rect.center(), 8.0, to_egui_color(fav));
                            if fav == self.pen_color {
                                ui.painter().circle_stroke(
                                    swatch_rect.center(),
                                    9.5,
                                    egui::Stroke::new(1.5, egui::Color32::WHITE),
                                );
                            }
                            if swatch_resp.clicked() {
                                self.pen_color = fav;
                                let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                                    color: self.pen_color,
                                    width: self.pen_width,
                                }));
                            }
                            if swatch_resp.secondary_clicked() {
                                let _ = vm.dispatch(NotebookCommand::RemoveFavoriteColor(fav));
                            }
                        }
                    } else if is_eraser {
                        if ui
                            .add(
                                egui::Slider::new(&mut self.eraser_radius, 6.0..=36.0)
                                    .text("Espessura da borracha"),
                            )
                            .changed()
                        {
                            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
                                radius: self.eraser_radius,
                            }));
                        }
                    } else if is_text {
                        let mut changed = false;
                        egui::ComboBox::from_id_salt("sys_font_picker")
                            .selected_text(&self.selected_font)
                            .show_ui(ui, |ui| {
                                for f in &self.system_fonts {
                                    if ui
                                        .selectable_value(&mut self.selected_font, f.clone(), f)
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                            });
                        if ui
                            .add(
                                egui::Slider::new(&mut self.selected_text_size, 10.0..=36.0)
                                    .text("Tam."),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        let mut rgb = [self.pen_color.r, self.pen_color.g, self.pen_color.b];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            self.pen_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                            changed = true;
                        }
                        if ui
                            .toggle_value(&mut self.text_bold, egui::RichText::new("B").strong())
                            .on_hover_text("Negrito")
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .toggle_value(
                                &mut self.text_underline,
                                egui::RichText::new("U").underline(),
                            )
                            .on_hover_text("Sublinhado")
                            .changed()
                        {
                            changed = true;
                        }
                        if ui
                            .toggle_value(
                                &mut self.text_strikethrough,
                                egui::RichText::new("S").strikethrough(),
                            )
                            .on_hover_text("Riscado")
                            .changed()
                        {
                            changed = true;
                        }
                        if changed {
                            let tool = Self::build_text_tool(
                                self.selected_text_size,
                                self.pen_color,
                                &self.selected_font,
                                self.text_bold,
                                self.text_underline,
                                self.text_strikethrough,
                            );
                            let _ = vm.dispatch(NotebookCommand::SelectTool(tool));
                        }
                    }

                    ui.separator();
                    if ui
                        .add_enabled(vm.can_undo(), egui::Button::new("↩"))
                        .on_hover_text("Desfazer (Ctrl+Z)")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::Undo);
                    }
                    if ui
                        .add_enabled(vm.can_redo(), egui::Button::new("↪"))
                        .on_hover_text("Refazer (Ctrl+Shift+Z)")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::Redo);
                    }
                });
            }
            RibbonTab::Selection => {
                ui.horizontal_wrapped(|ui| {
                    let is_rect = matches!(vm.active_tool(), ToolKind::RectSelect);
                    let is_lasso = matches!(vm.active_tool(), ToolKind::LassoSelect);
                    if ui
                        .selectable_label(is_rect, "▭")
                        .on_hover_text("Seleção por Retângulo")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::RectSelect));
                    }
                    if ui
                        .selectable_label(is_lasso, "〰")
                        .on_hover_text("Seleção por Laço")
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::LassoSelect));
                    }
                    ui.separator();
                    if ui.button("Selecionar Tudo (Ctrl+A)").clicked() {
                        let target = self
                            .last_focused_page
                            .unwrap_or_else(|| vm.active_spread().0);
                        let _ = vm.dispatch(NotebookCommand::SelectAllOnPage(target));
                    }
                    if ui
                        .add_enabled(
                            !vm.selection().is_empty(),
                            egui::Button::new("🗑 Apagar (Del)"),
                        )
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::DeleteSelection);
                    }
                    if ui
                        .add_enabled(!vm.selection().is_empty(), egui::Button::new("Limpar"))
                        .clicked()
                    {
                        let _ = vm.dispatch(NotebookCommand::ClearSelection);
                    }
                });
            }
            RibbonTab::PaperVisual => {
                ui.horizontal_wrapped(|ui| {
                    let mut pat = vm.notebook().paper_style.pattern;
                    ui.label("Papel:");
                    egui::ComboBox::from_id_salt("open_nb_pattern")
                        .selected_text(Self::pattern_label(pat))
                        .show_ui(ui, |ui| {
                            for option in [
                                PaperPattern::Ruled,
                                PaperPattern::Grid,
                                PaperPattern::DotGrid,
                                PaperPattern::Blank,
                            ] {
                                if ui
                                    .selectable_value(&mut pat, option, Self::pattern_label(option))
                                    .changed()
                                {
                                    let _ = vm.dispatch(NotebookCommand::SetPaperPattern(pat));
                                }
                            }
                        });

                    ui.separator();
                    let mut age = vm.notebook().paper_style.paper_age;
                    if ui
                        .add(egui::Slider::new(&mut age, 0.0..=1.0).text("Idade"))
                        .changed()
                    {
                        let _ = vm.dispatch(NotebookCommand::SetPaperAge(age));
                    }

                    let mut noise = vm.notebook().paper_style.paper_noise;
                    if ui
                        .add(egui::Slider::new(&mut noise, 0.0..=1.0).text("Fibras/Ruído"))
                        .changed()
                    {
                        let _ = vm.dispatch(NotebookCommand::SetPaperNoise(noise));
                    }

                    ui.separator();
                    let mut ghosting = vm.notebook().ghosting.enabled;
                    if ui.checkbox(&mut ghosting, "Ghosting").changed() {
                        let _ = vm.dispatch(NotebookCommand::SetGhostingEnabled(ghosting));
                    }
                    let mut opacity = vm.notebook().ghosting.opacity;
                    if ui
                        .add_enabled(
                            ghosting,
                            egui::Slider::new(&mut opacity, 0.0..=0.25).text("Intensidade"),
                        )
                        .changed()
                    {
                        let _ = vm.dispatch(NotebookCommand::SetGhostingOpacity(opacity));
                    }

                    ui.separator();
                    let mut turn_anim = vm.page_turn_animation_enabled();
                    if ui
                        .checkbox(&mut turn_anim, "Animar viragem de página")
                        .changed()
                    {
                        let _ = vm.dispatch(NotebookCommand::SetPageTurnAnimation(turn_anim));
                    }
                });
            }
            RibbonTab::Navigation => {
                ui.horizontal_wrapped(|ui| {
                    let (left_num, right_num) = vm.active_spread();
                    ui.label(format!("Páginas {} – {}", left_num.get(), right_num.get()));
                    ui.separator();
                    ui.label("Ir para página:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.page_jump_input).desired_width(44.0),
                    );
                    if ui.button("Ir").clicked() {
                        if let Ok(n) = self.page_jump_input.trim().parse::<usize>() {
                            if let Some(p) = PageNumber::new(n) {
                                let _ = vm.dispatch(NotebookCommand::JumpToPage(p));
                            }
                        }
                    }
                });
            }
        });

        trigger_close
    }

    fn draw_notebook_view(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        draw_wooden_desk_background(ui.painter(), ui.max_rect());

        if let Some(vm) = self.active_notebook.as_mut() {
            match vm.animation() {
                BookAnimationState::Opening { .. }
                | BookAnimationState::TurningPage { .. }
                | BookAnimationState::Closing { .. } => {
                    let _ = vm.dispatch(NotebookCommand::AdvanceAnimation {
                        delta_progress: 0.045,
                    });
                    ctx.request_repaint();
                }
                BookAnimationState::Closed => {
                    if let Some(closed) = self.active_notebook.take() {
                        self.library.sync_notebook(closed.notebook().clone());
                    }
                    self.opening_origin_rect = None;
                    return;
                }
                BookAnimationState::Open => {}
            }
        }

        // Cross-fade suave entre a estante e a mesa durante abrir/fechar
        if let Some(vm) = self.active_notebook.as_ref() {
            let fade = match vm.animation() {
                BookAnimationState::Opening { progress } => 1.0 - progress.clamp(0.0, 1.0),
                BookAnimationState::Closing { progress } => progress.clamp(0.0, 1.0),
                _ => 0.0,
            };
            if fade > 0.01 {
                let alpha = (fade * 140.0).round() as u8;
                ui.painter().rect_filled(ui.max_rect(), 0.0, egui::Color32::from_black_alpha(alpha));
            }
        }

        let trigger_close = self.draw_tabbed_ribbon(ui);
        ui.add_space(10.0);

        let (left_num, anim_state, left_page, right_page, paper, cover_col) = {
            let Some(vm) = self.active_notebook.as_ref() else {
                return;
            };
            let (l, r) = vm.active_spread();
            (
                l,
                vm.animation(),
                vm.notebook().page(l).cloned(),
                vm.notebook().page(r).cloned(),
                vm.notebook().paper_style.clone(),
                Self::cover_color(&vm.notebook().cover),
            )
        };

        let paper_tex = self.get_or_build_paper_texture(ctx, &paper);
        let avail = ui.available_size();
        let target_w = (avail.x - 130.0).max(460.0);
        let target_h = (avail.y - 32.0).max(340.0);

        // Animação realista de abrir/fechar com curva smoothstep
        let raw_open = match anim_state {
            BookAnimationState::Opening { progress } => progress.clamp(0.0, 1.0),
            BookAnimationState::Closing { progress } => 1.0 - progress.clamp(0.0, 1.0),
            _ => 1.0,
        };
        let open_factor = raw_open * raw_open * (3.0 - 2.0 * raw_open);

        let is_closed_phase = matches!(
            anim_state,
            BookAnimationState::Opening { progress } if progress < 0.35
        ) || matches!(
            anim_state,
            BookAnimationState::Closing { progress } if progress > 0.65
        );

        let mut nav_cmd: Option<NotebookCommand> = None;

        if is_closed_phase {
            let center = ui.available_rect_before_wrap().center();
            let start_rect = self.opening_origin_rect.unwrap_or_else(|| {
                egui::Rect::from_center_size(center, egui::vec2(156.0, 216.0))
            });
            let closed_target =
                egui::Rect::from_center_size(center, egui::vec2(target_w * 0.5, target_h));
            let t = (open_factor / 0.35).clamp(0.0, 1.0);
            let cur_rect = egui::Rect::from_min_max(
                start_rect.min.lerp(closed_target.min, t),
                start_rect.max.lerp(closed_target.max, t),
            );
            ui.painter().rect_filled(
                cur_rect.translate(egui::vec2(6.0, 8.0)),
                10.0,
                egui::Color32::from_black_alpha(95),
            );
            ui.painter()
                .rect_filled(cur_rect, 10.0, to_egui_color(cover_col));
            ui.painter().rect_stroke(
                cur_rect,
                10.0,
                egui::Stroke::new(2.0, egui::Color32::from_rgb(30, 24, 20)),
                egui::StrokeKind::Inside,
            );
        } else {
            let unfold_t = ((open_factor - 0.35) / 0.65).clamp(0.0, 1.0);
            let spread_w = target_w * (0.5 + 0.5 * unfold_t);
            let spread_h = target_h;
            let page_w = spread_w * 0.5;

            ui.horizontal_centered(|ui| {
                if ui
                    .add_enabled(left_num.get() > 1, egui::Button::new("◀"))
                    .clicked()
                {
                    nav_cmd = Some(NotebookCommand::PreviousSpread);
                }

                let (spread_rect, _) =
                    ui.allocate_exact_size(egui::vec2(spread_w, spread_h), egui::Sense::hover());
                draw_book_backdrop_and_stack(ui.painter(), spread_rect, cover_col, &paper);

                let left_rect =
                    egui::Rect::from_min_size(spread_rect.min, egui::vec2(page_w, spread_h));
                let right_rect = egui::Rect::from_min_size(
                    egui::pos2(spread_rect.left() + page_w, spread_rect.top()),
                    egui::vec2(page_w, spread_h),
                );

                if let (Some(vm), Some(lp)) = (self.active_notebook.as_mut(), left_page) {
                    draw_page_in_rect(
                        ui,
                        vm,
                        &mut self.active_stroke,
                        &mut self.active_sel_drag,
                        &mut self.inline_edit,
                        &mut self.last_focused_page,
                        Some(&paper_tex),
                        lp,
                        &paper,
                        left_rect,
                        true,
                    );
                }
                if let (Some(vm), Some(rp)) = (self.active_notebook.as_mut(), right_page) {
                    draw_page_in_rect(
                        ui,
                        vm,
                        &mut self.active_stroke,
                        &mut self.active_sel_drag,
                        &mut self.inline_edit,
                        &mut self.last_focused_page,
                        Some(&paper_tex),
                        rp,
                        &paper,
                        right_rect,
                        false,
                    );
                }

                draw_center_fold_shadow(ui.painter(), spread_rect);
                draw_page_turn_overlay(ui.painter(), spread_rect, &paper, anim_state);

                if ui.button("▶").clicked() {
                    nav_cmd = Some(NotebookCommand::NextSpread);
                }
            });
        }

        if let Some(cmd) = nav_cmd {
            if let Some(vm) = self.active_notebook.as_mut() {
                let _ = vm.dispatch(cmd);
                self.inline_edit = None;
            }
        }

        if trigger_close {
            self.request_close_notebook();
        }
    }
}

impl eframe::App for CadernoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_keyboard_shortcuts(ctx);
        self.draw_top_menu_bar(ctx);
        self.draw_cover_editor_modal(ctx);
        self.draw_info_modal(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.active_notebook.is_some() {
                self.draw_notebook_view(ctx, ui);
            } else {
                self.draw_bookshelf(ctx, ui);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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