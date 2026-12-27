use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_model::{
    AppConfig, ColorRgba, CoverStyle, ImageId, InMemoryNotebookStore, JsonFileNotebookStore,
    Language, NotebookStore, PageNumber, PaperPattern, PaperStyle, PaperTheme, ShelfTheme,
    StrokePoint,
};
use core_vm::{
    EraserMode, LibraryCommand, LibraryViewModel, NotebookCommand, NotebookViewModel, ShapeKind,
    ToolKind,
};
use eframe::egui;

use crate::book_renderer::{
    ActiveImageResize, ActiveMoveDrag, ActiveSelectionDrag, ActiveShapeDrag, ActiveTableDividerDrag,
    ActiveTableDrag, ActiveTextTransform, ActiveTransformState, InlineTextEdit, PageContextAction,
};
use crate::bookshelf_ui::{BookshelfAction, BookshelfState, draw_bookshelf};
use crate::cover_editor::{
    CoverEditorDraft, NotebookInfoModal, draw_cover_editor_modal, draw_info_modal,
};
use crate::fonts::register_system_fonts;
use crate::i18n::Strings;
use crate::notebook_view::{NotebookViewContext, adjacent_page, draw_notebook_view};
use crate::pdf_export::{PdfExportModal, draw_pdf_export_modal};
use crate::ribbon_ui::{PageViewPreference, RibbonState, RibbonTab, build_text_tool};
use crate::textures::generate_paper_texture_image;
use crate::updater::{
    UpdateChecker, UpdateStatus, apply_update_and_restart, current_app_version, open_url_in_browser,
};

pub struct CadernoApp {
    pub library: LibraryViewModel,
    pub active_notebook: Option<NotebookViewModel>,
    active_stroke: Option<(PageNumber, Vec<StrokePoint>)>,
    active_shape: Option<ActiveShapeDrag>,
    active_table: Option<ActiveTableDrag>,
    active_table_divider: Option<ActiveTableDividerDrag>,
    active_image_resize: Option<ActiveImageResize>,
    active_transform: Option<ActiveTransformState>,
    active_sel_drag: Option<ActiveSelectionDrag>,
    active_move_drag: Option<ActiveMoveDrag>,
    active_text_transform: Option<ActiveTextTransform>,
    inline_edit: Option<InlineTextEdit>,
    last_focused_page: Option<PageNumber>,
    single_page_cursor: PageNumber,
    last_single_page: bool,
    /// Evita colar duas vezes quando `Ctrl+V` gera `Event::Paste` na pressão e
    /// um evento de libertação da tecla `V` no frame seguinte.
    paste_shortcut_press_seen: bool,
    page_jump_input: String,
    system_fonts: Vec<String>,
    selected_font: String,
    selected_text_size: f32,
    text_bold: bool,
    text_underline: bool,
    text_strikethrough: bool,
    pen_color: ColorRgba,
    pen_width: f32,
    highlighter_color: ColorRgba,
    highlighter_width: f32,
    eraser_radius: f32,
    eraser_mode: EraserMode,
    shape_kind: ShapeKind,
    shape_filled: bool,
    table_rows: usize,
    table_cols: usize,
    active_tab: RibbonTab,
    view_pref: PageViewPreference,
    cover_draft: CoverEditorDraft,
    info_modal: Option<NotebookInfoModal>,
    cover_textures: HashMap<PathBuf, egui::TextureHandle>,
    image_textures: HashMap<ImageId, egui::TextureHandle>,
    paper_texture_cache: Option<((u8, u8, u8, u8), egui::TextureHandle)>,
    book_open_animation_enabled: bool,
    opening_origin_rect: Option<egui::Rect>,
    settings_error: Option<String>,
    settings_open: bool,
    help_open: bool,
    fullscreen: bool,
    startup_maximize_pending: bool,
    paper_theme: PaperTheme,
    language: Language,
    shelf_theme: ShelfTheme,
    updater: UpdateChecker,
    autosave_enabled: bool,
    pdf_export_requested: bool,
    insert_image_requested: bool,
    start_transform_requested: bool,
    tool_switched: bool,
    pdf_modal: Option<PdfExportModal>,
    bookshelf_notice: Option<(String, bool)>,
    last_window_title: String,
}

const AUTOSAVE_IDLE: Duration = Duration::from_millis(1200);

impl CadernoApp {
    fn seed_initial_notebooks(library: &mut LibraryViewModel) {
        if !library.summaries().is_empty() {
            return;
        }
        let _ = library.dispatch(LibraryCommand::CreateNotebook {
            title: "Caderno de Notas".into(),
            group: None,
            tags: Vec::new(),
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(46, 86, 122),
            },
            paper_pattern: PaperPattern::Ruled,
            paper_age: 0.45,
        });
        let _ = library.dispatch(LibraryCommand::CreateNotebook {
            title: "Diário de Projetos".into(),
            group: Some("Rascunhos".into()),
            tags: vec!["Rascunhos".into()],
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
        let cfg = AppConfig::load();

        Self {
            library,
            active_notebook: None,
            active_stroke: None,
            active_shape: None,
            active_table: None,
            active_table_divider: None,
            active_image_resize: None,
            active_transform: None,
            active_sel_drag: None,
            active_move_drag: None,
            active_text_transform: None,
            inline_edit: None,
            last_focused_page: None,
            single_page_cursor: PageNumber::new(1).expect("1 is non-zero"),
            last_single_page: false,
            paste_shortcut_press_seen: false,
            page_jump_input: "1".to_string(),
            system_fonts,
            selected_font,
            selected_text_size: 16.0,
            text_bold: false,
            text_underline: false,
            text_strikethrough: false,
            pen_color: ColorRgba::rgb(28, 42, 68),
            pen_width: 2.2,
            highlighter_color: ColorRgba::rgba(255, 238, 88, 95),
            highlighter_width: 18.0,
            eraser_radius: 14.0,
            // Borracha por área é o modo padrão.
            eraser_mode: EraserMode::Area,
            shape_kind: ShapeKind::Line,
            shape_filled: false,
            table_rows: 3,
            table_cols: 3,
            active_tab: RibbonTab::Write,
            view_pref: PageViewPreference::Auto,
            cover_draft: CoverEditorDraft::default(),
            info_modal: None,
            cover_textures: HashMap::new(),
            image_textures: HashMap::new(),
            paper_texture_cache: None,
            book_open_animation_enabled: true,
            opening_origin_rect: None,
            settings_error: None,
            settings_open: false,
            help_open: false,
            fullscreen: false,
            startup_maximize_pending: true,
            paper_theme: if cfg.paper_theme == PaperTheme::ClassicPaper && cfg.dark_mode {
                PaperTheme::DarkSlate
            } else {
                cfg.paper_theme
            },
            language: cfg.language,
            shelf_theme: cfg.shelf_theme,
            updater: UpdateChecker::new(),
            autosave_enabled: cfg.autosave_enabled,
            pdf_export_requested: false,
            insert_image_requested: false,
            start_transform_requested: false,
            tool_switched: false,
            pdf_modal: None,
            bookshelf_notice: None,
            last_window_title: "Caderno Digital".to_string(),
        }
    }

    fn persist_config(&mut self) {
        let mut cfg = AppConfig::load();
        cfg.autosave_enabled = self.autosave_enabled;
        cfg.dark_mode = self.paper_theme.is_dark();
        cfg.paper_theme = self.paper_theme;
        cfg.language = self.language;
        cfg.shelf_theme = self.shelf_theme;
        match cfg.save() {
            Ok(()) => self.settings_error = None,
            Err(err) => {
                self.settings_error = Some(format!("Falha ao guardar configuração: {err:?}"));
            }
        }
    }

    fn close_inline_edit_and_cleanup(&mut self) {
        if let (Some(edit), Some(vm)) = (self.inline_edit.take(), self.active_notebook.as_mut()) {
            if edit.buffer.trim().is_empty() {
                let _ = vm.dispatch(NotebookCommand::DeleteTextBox {
                    page: edit.page,
                    id: edit.id,
                });
            } else {
                let _ = vm.dispatch(NotebookCommand::UpdateTextBox {
                    page: edit.page,
                    id: edit.id,
                    content: edit.buffer,
                });
            }
        }
    }

    fn insert_image_from_file(&mut self, page: PageNumber) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Inserir imagem na página")
            .add_filter("Imagens", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let Ok(img) = image::open(&path) else {
            self.settings_error = Some("Não foi possível abrir a imagem selecionada.".to_string());
            return;
        };
        self.insert_dynamic_image_on_page(page, img);
    }

    fn insert_image_from_clipboard(&mut self, page: PageNumber) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        let Ok(cb_img) = clipboard.get_image() else {
            return;
        };
        let Some(rgba) = image::RgbaImage::from_raw(
            cb_img.width as u32,
            cb_img.height as u32,
            cb_img.bytes.into_owned(),
        ) else {
            return;
        };
        self.insert_dynamic_image_on_page(page, image::DynamicImage::ImageRgba8(rgba));
    }

    fn insert_dynamic_image_on_page(&mut self, page: PageNumber, img: image::DynamicImage) {
        let orig_w = img.width().max(1) as f32;
        let orig_h = img.height().max(1) as f32;
        let max_w = 280.0f32;
        let scale = (max_w / orig_w).min(1.0);
        let target_w = (orig_w * scale).max(40.0);
        let target_h = (orig_h * scale).max(40.0);

        let mut png_bytes = Vec::new();
        let mut cursor = Cursor::new(&mut png_bytes);
        if img.write_to(&mut cursor, image::ImageFormat::Png).is_err() {
            return;
        }
        if let Some(vm) = self.active_notebook.as_mut() {
            let _ = vm.dispatch(NotebookCommand::AddImage {
                page,
                x: 40.0,
                y: 60.0,
                width: target_w,
                height: target_h,
                png_bytes,
            });
        }
    }

    fn start_transform_on_page(&mut self, page: PageNumber) {
        if let Some(vm) = self.active_notebook.as_ref() {
            self.active_transform = ActiveTransformState::from_selection(vm, page);
        }
    }

    /// Cola a seleção copiada na página indicada e entra imediatamente em modo
    /// de transformação para a poder posicionar, escalar ou rodar.
    /// Devolve `false` se não houver conteúdo copiado.
    fn paste_selection_in_transform(&mut self, page: PageNumber) -> bool {
        let has_content = self
            .active_notebook
            .as_ref()
            .is_some_and(|vm| vm.has_clipboard_content());
        if !has_content {
            return false;
        }
        if let Some(vm) = self.active_notebook.as_mut() {
            let _ = vm.dispatch(NotebookCommand::PasteClipboard { page });
        }
        self.start_transform_on_page(page);
        true
    }

    fn open_pdf_export_modal(&mut self) {
        if let Some(vm) = self.active_notebook.as_ref() {
            let current_spread = vm.active_spread();
            let pre: Vec<PageNumber> = vec![current_spread.0, current_spread.1];
            self.pdf_modal = Some(PdfExportModal::new(vm.notebook().clone(), &pre));
        }
    }

    fn reload_library_from_config(&mut self) {
        self.active_notebook = None;
        self.inline_edit = None;
        self.active_transform = None;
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
                self.settings_error =
                    Some(format!("Não foi possível carregar os cadernos: {err:?}"));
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
        // F11 alterna ecrã inteiro em qualquer momento.
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }

        // Esc fecha caixa de texto em edição (mesmo quando tem foco) ou cancela transformação.
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.inline_edit.is_some() {
                self.close_inline_edit_and_cleanup();
                return;
            }
            if self.active_transform.is_some() {
                self.active_transform = None;
                return;
            }
        }

        if self.cover_draft.open
            || self.info_modal.is_some()
            || self.settings_open
            || self.help_open
            || self.inline_edit.is_some()
            || ctx.wants_keyboard_input()
        {
            return;
        }
        let Some(vm) = self.active_notebook.as_ref() else {
            return;
        };
        let target_page = if self.last_single_page {
            self.single_page_cursor
        } else {
            self.last_focused_page
                .unwrap_or_else(|| vm.active_spread().0)
        };

        let (
            ctrl_s,
            ctrl_z,
            ctrl_shift_z,
            ctrl_c,
            copy_event,
            paste_event,
            ctrl_v_key,
            v_released,
            v_release_with_ctrl,
            ctrl_a,
            ctrl_t,
            del,
            left,
            right,
            key_c,
            key_h,
            key_b,
            key_t,
            key_f,
            key_s,
            key_l,
            key_m,
        ) = ctx.input(|i| {
            let ctrl = i.modifiers.command || i.modifiers.ctrl;
            let no_mod = !ctrl && !i.modifiers.alt;
            // O backend egui-winit converte Ctrl+C/Ctrl+V em Event::Copy/Event::Paste
            // e não emite Event::Key na pressão; quando o clipboard do sistema não tem
            // texto (ex.: apenas imagem ou vazio), só chega o evento de libertação da tecla.
            let mut copy_event = false;
            let mut paste_event = false;
            let mut v_released = false;
            let mut v_release_with_ctrl = false;
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => copy_event = true,
                    egui::Event::Paste(_) => paste_event = true,
                    egui::Event::Key {
                        key: egui::Key::V,
                        pressed: false,
                        modifiers,
                        ..
                    } => {
                        v_released = true;
                        if modifiers.command || modifiers.ctrl {
                            v_release_with_ctrl = true;
                        }
                    }
                    _ => {}
                }
            }
            (
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::C),
                copy_event,
                paste_event,
                ctrl && i.key_pressed(egui::Key::V),
                v_released,
                v_release_with_ctrl,
                ctrl && i.key_pressed(egui::Key::A),
                ctrl && i.key_pressed(egui::Key::T),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                no_mod && i.key_pressed(egui::Key::C),
                no_mod && i.key_pressed(egui::Key::H),
                no_mod && i.key_pressed(egui::Key::B),
                no_mod && i.key_pressed(egui::Key::T),
                no_mod && i.key_pressed(egui::Key::F),
                no_mod && i.key_pressed(egui::Key::S),
                no_mod && i.key_pressed(egui::Key::L),
                no_mod && i.key_pressed(egui::Key::M),
            )
        });

        let copy_shortcut = copy_event || ctrl_c;
        let paste_shortcut = paste_event || ctrl_v_key;
        let mut trigger_paste = false;
        if v_released {
            if self.paste_shortcut_press_seen {
                // A pressão já foi tratada (Event::Paste); consome o evento de libertação.
                self.paste_shortcut_press_seen = false;
            } else if v_release_with_ctrl {
                // Pressão engolida pelo egui-winit sem Event::Paste (clipboard sem texto).
                trigger_paste = true;
            }
        }
        if paste_shortcut && !self.paste_shortcut_press_seen && !v_released {
            self.paste_shortcut_press_seen = true;
            trigger_paste = true;
        }
        if trigger_paste {
            let pasted_selection = self.paste_selection_in_transform(target_page);
            if !pasted_selection {
                self.insert_image_from_clipboard(target_page);
            }
            return;
        }
        if ctrl_t {
            self.start_transform_on_page(target_page);
            return;
        }

        let single_page = self.last_single_page;
        let cursor_page = self.single_page_cursor;
        let Some(vm) = self.active_notebook.as_mut() else {
            return;
        };

        if ctrl_s {
            let _ = vm.dispatch(NotebookCommand::Save);
        } else if ctrl_shift_z {
            let _ = vm.dispatch(NotebookCommand::Redo);
        } else if ctrl_z {
            let _ = vm.dispatch(NotebookCommand::Undo);
        } else if copy_shortcut {
            let _ = vm.dispatch(NotebookCommand::CopySelection);
        } else if ctrl_a {
            let _ = vm.dispatch(NotebookCommand::SelectAllOnPage(target_page));
        } else if del {
            let _ = vm.dispatch(NotebookCommand::DeleteSelection);
        } else if left {
            if single_page {
                if let Some(prev) = adjacent_page(cursor_page, false) {
                    let _ = vm.dispatch(NotebookCommand::JumpToPage(prev));
                    self.single_page_cursor = prev;
                    self.last_focused_page = Some(prev);
                }
            } else {
                let _ = vm.dispatch(NotebookCommand::PreviousSpread);
            }
        } else if right {
            if single_page {
                if let Some(next) = adjacent_page(cursor_page, true) {
                    let _ = vm.dispatch(NotebookCommand::JumpToPage(next));
                    self.single_page_cursor = next;
                    self.last_focused_page = Some(next);
                }
            } else {
                let _ = vm.dispatch(NotebookCommand::NextSpread);
            }
        } else if key_c {
            self.active_tab = RibbonTab::Write;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                color: self.pen_color,
                width: self.pen_width,
            }));
        } else if key_h {
            self.active_tab = RibbonTab::Write;
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Highlighter {
                color: self.highlighter_color,
                width: self.highlighter_width,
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
                filled: self.shape_filled,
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
        self.close_inline_edit_and_cleanup();
        self.active_transform = None;
        if let Some(vm) = self.active_notebook.as_mut() {
            let _ = vm.dispatch(NotebookCommand::AutoSave);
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
        let strings = Strings::new(self.language);
        egui::TopBottomPanel::top("top_menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button(strings.menu_file(), |ui| {
                    if ui
                        .button(format!("➕ {}...", strings.new_notebook()))
                        .clicked()
                    {
                        self.cover_draft = CoverEditorDraft {
                            open: true,
                            ..Default::default()
                        };
                        ui.close_menu();
                    }
                    if let Some(vm) = self.active_notebook.as_mut() {
                        if ui
                            .button(format!("💾 {} (Ctrl+S)", strings.save()))
                            .clicked()
                        {
                            let _ = vm.dispatch(NotebookCommand::Save);
                            ui.close_menu();
                        }
                        if ui
                            .button(format!("📄 {}", strings.export_pdf()))
                            .clicked()
                        {
                            ui.close_menu();
                            self.open_pdf_export_modal();
                        }
                        if ui.button(strings.back_to_shelf()).clicked() {
                            ui.close_menu();
                            self.request_close_notebook();
                        }
                    }
                });

                ui.menu_button(strings.menu_edit(), |ui| {
                    let can_undo = self.active_notebook.as_ref().is_some_and(|v| v.can_undo());
                    let can_redo = self.active_notebook.as_ref().is_some_and(|v| v.can_redo());
                    let can_transform = self
                        .active_notebook
                        .as_ref()
                        .is_some_and(|v| !v.selection().is_empty());
                    if ui
                        .add_enabled(
                            can_undo,
                            egui::Button::new(format!("↩ {}", strings.undo())),
                        )
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_mut() {
                            let _ = vm.dispatch(NotebookCommand::Undo);
                        }
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            can_redo,
                            egui::Button::new(format!("↪ {}", strings.redo())),
                        )
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_mut() {
                            let _ = vm.dispatch(NotebookCommand::Redo);
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    let can_copy = self
                        .active_notebook
                        .as_ref()
                        .is_some_and(|v| !v.selection().is_empty());
                    let can_paste = self
                        .active_notebook
                        .as_ref()
                        .is_some_and(|v| v.has_clipboard_content());
                    if ui
                        .add_enabled(
                            can_copy,
                            egui::Button::new(format!("📄 {}", strings.copy_selection())),
                        )
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_mut() {
                            let _ = vm.dispatch(NotebookCommand::CopySelection);
                        }
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            can_paste,
                            egui::Button::new(format!("📋 {}", strings.paste_selection())),
                        )
                        .clicked()
                    {
                        let page = if self.last_single_page {
                            self.single_page_cursor
                        } else {
                            self.last_focused_page
                                .or_else(|| {
                                    self.active_notebook
                                        .as_ref()
                                        .map(|v| v.active_spread().0)
                                })
                                .unwrap_or_else(|| {
                                    PageNumber::new(1).expect("1 is non-zero")
                                })
                        };
                        self.paste_selection_in_transform(page);
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            can_transform,
                            egui::Button::new(format!("⟲ {}", strings.transform())),
                        )
                        .clicked()
                    {
                        if let Some(vm) = self.active_notebook.as_ref() {
                            let page = self
                                .last_focused_page
                                .unwrap_or_else(|| vm.active_spread().0);
                            self.start_transform_on_page(page);
                        }
                        ui.close_menu();
                    }
                    if self.active_notebook.is_some() {
                        if ui
                            .button(format!("🖼 {}", strings.insert_image()))
                            .clicked()
                        {
                            self.insert_image_requested = true;
                            ui.close_menu();
                        }
                    }
                });

                if ui.button(strings.menu_settings()).clicked() {
                    self.settings_open = true;
                }
                if ui.button(strings.menu_help()).clicked() {
                    self.help_open = true;
                }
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

    fn draw_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let strings = Strings::new(self.language);
        let mut open = self.settings_open;
        let mut changed = false;

        egui::Window::new(strings.menu_settings())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strings.language_label());
                    egui::ComboBox::from_id_salt("settings_lang_combo")
                        .selected_text(Strings::language_name(self.language))
                        .show_ui(ui, |ui| {
                            for lang in [Language::Pt, Language::En, Language::Es] {
                                if ui
                                    .selectable_value(
                                        &mut self.language,
                                        lang,
                                        Strings::language_name(lang),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("Tema de cores do caderno:");
                    egui::ComboBox::from_id_salt("settings_paper_theme")
                        .selected_text(strings.paper_theme_name(self.paper_theme))
                        .show_ui(ui, |ui| {
                            for theme in [
                                PaperTheme::ClassicPaper,
                                PaperTheme::WarmSepia,
                                PaperTheme::DarkSlate,
                                PaperTheme::Midnight,
                                PaperTheme::Forest,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut self.paper_theme,
                                        theme,
                                        strings.paper_theme_name(theme),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                ui.weak("O tema da janela e dos menus segue automaticamente o modo do sistema.");
                ui.horizontal(|ui| {
                    ui.label(strings.shelf_appearance());
                    egui::ComboBox::from_id_salt("settings_shelf_theme")
                        .selected_text(strings.shelf_theme_name(self.shelf_theme))
                        .show_ui(ui, |ui| {
                            for theme in [
                                ShelfTheme::ClassicWood,
                                ShelfTheme::DarkWalnut,
                                ShelfTheme::LightOak,
                                ShelfTheme::Slate,
                            ] {
                                if ui
                                    .selectable_value(
                                        &mut self.shelf_theme,
                                        theme,
                                        strings.shelf_theme_name(theme),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                        });
                });
                if ui
                    .checkbox(&mut self.fullscreen, "Ecrã inteiro (F11)")
                    .changed()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                ui.horizontal(|ui| {
                    ui.label("Visualização de páginas:");
                    ui.selectable_value(&mut self.view_pref, PageViewPreference::Auto, "Auto");
                    ui.selectable_value(&mut self.view_pref, PageViewPreference::Double, "Dupla");
                    ui.selectable_value(&mut self.view_pref, PageViewPreference::Single, "Única");
                });
                ui.checkbox(
                    &mut self.book_open_animation_enabled,
                    "Animar abrir/fechar caderno",
                );
                ui.separator();

                if ui
                    .checkbox(&mut self.autosave_enabled, strings.autosave())
                    .changed()
                {
                    changed = true;
                }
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
                            Ok(()) => self.reload_library_from_config(),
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
                }
                ui.weak(format!("Versão atual: v{}", current_app_version()));
                ui.add_space(6.0);
                if ui.button(strings.close()).clicked() {
                    self.settings_open = false;
                }
            });

        if changed {
            self.persist_config();
        }
        if !open {
            self.settings_open = false;
        }
    }

    fn draw_help_modal(&mut self, ctx: &egui::Context) {
        if !self.help_open {
            return;
        }
        let strings = Strings::new(self.language);
        let mut open = self.help_open;
        egui::Window::new(strings.menu_help())
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                ui.heading("Guia rápido — Caderno Digital");
                ui.separator();
                ui.strong("Atalhos de teclado:");
                ui.label("• C — Caneta  |  H — Marcador  |  B — Borracha");
                ui.label("• T — Texto   |  F — Formas    |  S / L / M — Seleção / Laço / Mover");
                ui.label("• Ctrl+S — Guardar  |  Ctrl+Z / Ctrl+Shift+Z — Desfazer / Refazer");
                ui.label("• Ctrl+A — Selecionar tudo  |  Ctrl+T — Transformar (mover, escalar, rodar)");
                ui.label("• Ctrl+C / Ctrl+V — Copiar / Colar seleção (em transformação)  |  Del — Apagar seleção");
                ui.label("• Ctrl+V (sem seleção copiada) — Colar imagem  |  Esc — Fechar caixa de texto / cancelar");
                ui.label("• ← / → — Mudar de página (1 página de cada vez em modo único)");
                ui.label("• F11 — Alternar ecrã inteiro");
                ui.separator();
                ui.strong("Dicas úteis:");
                ui.label("• Clique com o botão direito numa página para abrir o menu rápido.");
                ui.label("• Na ferramenta Tabela, arraste para criar e depois arraste as divisórias.");
                ui.label("• Links (https://...) dentro de blocos de texto são abertos no navegador.");
                ui.label("• Em janela estreita (split screen), o modo página única ativa-se automaticamente.");
                ui.add_space(6.0);
                if ui.button(strings.close()).clicked() {
                    self.help_open = false;
                }
            });
        if !open {
            self.help_open = false;
        }
    }
}

impl eframe::App for CadernoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Garante que o Windows realmente maximiza a janela após a criação do HWND
        // (evita o bug do winit em que o ícone aparece maximizado mas o tamanho fica em janela).
        if self.startup_maximize_pending {
            self.startup_maximize_pending = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }

        // O modo de cor da janela segue automaticamente o tema do sistema operativo (Windows/macOS/Linux).
        let system_is_dark = match ctx.system_theme() {
            Some(egui::Theme::Dark) => true,
            Some(egui::Theme::Light) => false,
            None => false,
        };
        ctx.set_visuals(if system_is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });

        self.updater.poll();
        self.handle_keyboard_shortcuts(ctx);

        // Autosave configurável com período de inatividade + repaint para indicadores.
        let mut autosave_err: Option<String> = None;
        if let Some(vm) = self.active_notebook.as_mut() {
            if self.autosave_enabled && vm.should_autosave(Instant::now(), AUTOSAVE_IDLE) {
                if let Err(err) = vm.dispatch(NotebookCommand::AutoSave) {
                    autosave_err = Some(format!("Falha no autosave: {err:?}"));
                }
            }
            if vm.has_unsaved_changes() {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            if vm.save_feedback_active() {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
        if let Some(err) = autosave_err {
            self.settings_error = Some(err);
        }

        if self.pdf_export_requested {
            self.pdf_export_requested = false;
            self.open_pdf_export_modal();
        }
        if self.insert_image_requested {
            self.insert_image_requested = false;
            if let Some(vm) = self.active_notebook.as_ref() {
                let page = self
                    .last_focused_page
                    .unwrap_or_else(|| vm.active_spread().0);
                self.insert_image_from_file(page);
            }
        }
        if self.start_transform_requested {
            self.start_transform_requested = false;
            if let Some(vm) = self.active_notebook.as_ref() {
                let page = if self.last_single_page {
                    self.single_page_cursor
                } else {
                    self.last_focused_page
                        .unwrap_or_else(|| vm.active_spread().0)
                };
                self.start_transform_on_page(page);
            }
        }

        // Título da janela com indicador de alterações por guardar.
        let desired_title = match self.active_notebook.as_ref() {
            Some(vm) => format!(
                "{}{} — Caderno Digital",
                vm.notebook().title,
                if vm.has_unsaved_changes() { " ●" } else { "" }
            ),
            None => "Caderno Digital".to_string(),
        };
        if desired_title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired_title.clone()));
            self.last_window_title = desired_title;
        }

        self.draw_top_menu_bar(ctx);
        self.draw_settings_modal(ctx);
        self.draw_help_modal(ctx);
        draw_cover_editor_modal(ctx, &mut self.library, &mut self.cover_draft);
        draw_info_modal(ctx, &mut self.library, &mut self.info_modal);
        draw_pdf_export_modal(ctx, &mut self.pdf_modal);

        let strings = Strings::new(self.language);

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.active_notebook.is_some() {
                let last_focused = if self.last_single_page {
                    Some(self.single_page_cursor)
                } else {
                    self.last_focused_page
                };
                let active_inline = self.inline_edit.as_ref().map(|e| (e.page, e.id));
                let mut jump_target: Option<PageNumber> = None;
                let mut view = NotebookViewContext {
                    active_notebook: &mut self.active_notebook,
                    active_stroke: &mut self.active_stroke,
                    active_shape: &mut self.active_shape,
                    active_table: &mut self.active_table,
                    active_table_divider: &mut self.active_table_divider,
                    active_image_resize: &mut self.active_image_resize,
                    active_transform: &mut self.active_transform,
                    active_sel_drag: &mut self.active_sel_drag,
                    active_move_drag: &mut self.active_move_drag,
                    active_text_transform: &mut self.active_text_transform,
                    inline_edit: &mut self.inline_edit,
                    last_focused_page: &mut self.last_focused_page,
                    single_page_cursor: &mut self.single_page_cursor,
                    opening_origin_rect: &mut self.opening_origin_rect,
                    image_textures: &mut self.image_textures,
                    dark_mode: self.paper_theme.is_dark(),
                    ribbon: RibbonState {
                        active_tab: &mut self.active_tab,
                        pen_color: &mut self.pen_color,
                        pen_width: &mut self.pen_width,
                        highlighter_color: &mut self.highlighter_color,
                        highlighter_width: &mut self.highlighter_width,
                        eraser_radius: &mut self.eraser_radius,
                        eraser_mode: &mut self.eraser_mode,
                        shape_kind: &mut self.shape_kind,
                        shape_filled: &mut self.shape_filled,
                        table_rows: &mut self.table_rows,
                        table_cols: &mut self.table_cols,
                        system_fonts: &self.system_fonts,
                        selected_font: &mut self.selected_font,
                        selected_text_size: &mut self.selected_text_size,
                        text_bold: &mut self.text_bold,
                        text_underline: &mut self.text_underline,
                        text_strikethrough: &mut self.text_strikethrough,
                        page_jump_input: &mut self.page_jump_input,
                        last_focused_page: last_focused,
                        jump_target: &mut jump_target,
                        active_inline_edit: active_inline,
                        open_pdf_export: &mut self.pdf_export_requested,
                        insert_image_requested: &mut self.insert_image_requested,
                        start_transform_requested: &mut self.start_transform_requested,
                        view_pref: &mut self.view_pref,
                        strings,
                        tool_switched: &mut self.tool_switched,
                    },
                };
                let paper_cache = &mut self.paper_texture_cache;
                let paper_theme = self.paper_theme;
                let mut get_tex =
                    |ctx: &egui::Context, paper: &PaperStyle, dark: bool| -> egui::TextureHandle {
                        let base = match paper_theme {
                            PaperTheme::ClassicPaper => paper.effective_base_color_for_theme(false),
                            PaperTheme::WarmSepia => ColorRgba::rgb(236, 220, 190),
                            PaperTheme::DarkSlate => ColorRgba::rgb(42, 46, 54),
                            PaperTheme::Midnight => ColorRgba::rgb(26, 30, 42),
                            PaperTheme::Forest => ColorRgba::rgb(30, 42, 36),
                        };
                        let _ = dark;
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
                self.last_single_page = res.is_single_page;
                if let Some(target) = jump_target {
                    self.single_page_cursor = target;
                    self.last_focused_page = Some(target);
                }
                if let Some(closed) = res.closed_notebook {
                    self.library.sync_notebook(closed);
                }
                match res.context_action {
                    PageContextAction::None => {}
                    PageContextAction::InsertImageFile(p) => self.insert_image_from_file(p),
                    PageContextAction::PasteImageClipboard(p) => {
                        self.insert_image_from_clipboard(p)
                    }
                    PageContextAction::PasteSelection(p) => {
                        self.paste_selection_in_transform(p);
                    }
                    PageContextAction::StartTransform(p) => self.start_transform_on_page(p),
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
                    notice: &mut self.bookshelf_notice,
                    shelf_theme: self.shelf_theme,
                    strings,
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
                        self.single_page_cursor = vm.notebook().last_edited_page;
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
    use crate::book_renderer::{split_text_with_urls, to_egui_color};
    use crate::cover_editor::CoverKindChoice;
    use core_model::{Stroke, StrokeId};

    fn test_app(ctx: &egui::Context) -> CadernoApp {
        let store = Arc::new(InMemoryNotebookStore::default());
        CadernoApp::with_store(ctx, store)
    }

    #[test]
    fn app_initializes_with_bookshelf_and_defaults() {
        let ctx = egui::Context::default();
        let app = test_app(&ctx);
        assert!(app.active_notebook.is_none());
        assert_eq!(app.library.summaries().len(), 2);
        assert_eq!(app.eraser_mode, EraserMode::Area);
        assert!(!app.fullscreen);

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
            is_highlighter: false,
            filled: false,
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
        assert!(matches!(
            draft.build_cover_style(),
            CoverStyle::Image { .. }
        ));
    }

    #[test]
    fn paste_selection_in_transform_enters_transform_mode_on_target_page() {
        use core_model::{CoverStyle, Notebook, NotebookId};

        let ctx = egui::Context::default();
        let notebook = Notebook::new(
            NotebookId::new("nb-paste-transform"),
            "Colar Transformar",
            CoverStyle::default(),
        );
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![notebook]));
        let mut app = CadernoApp::with_store(&ctx, store);
        let id = app.library.summaries()[0].id.clone();
        let vm = app.library.open_notebook(&id).unwrap();
        app.active_notebook = Some(vm);

        let p1 = PageNumber::new(1).unwrap();
        let p3 = PageNumber::new(3).unwrap();
        let vm = app.active_notebook.as_mut().unwrap();
        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![
                StrokePoint { x: 20.0, y: 30.0, pressure: 1.0 },
                StrokePoint { x: 80.0, y: 60.0, pressure: 1.0 },
            ],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        vm.dispatch(NotebookCommand::CopySelection).unwrap();

        // Sem conteúdo copiado não entra em transformação.
        let mut empty_app = test_app(&ctx);
        let empty_id = empty_app.library.summaries()[0].id.clone();
        let empty_vm = empty_app.library.open_notebook(&empty_id).unwrap();
        empty_app.active_notebook = Some(empty_vm);
        assert!(!empty_app.paste_selection_in_transform(p1));
        assert!(empty_app.active_transform.is_none());

        // Com seleção copiada, cola na página alvo e ativa a transformação.
        assert!(app.paste_selection_in_transform(p3));
        let transform = app.active_transform.as_ref().unwrap();
        assert_eq!(transform.page, p3);
        assert!(transform.half_size.0 > 0.0 && transform.half_size.1 > 0.0);
        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(active.notebook().page(p3).unwrap().layers.strokes.len(), 1);
        assert_eq!(active.selection().page, Some(p3));
        assert_eq!(active.selection().strokes.len(), 1);
        assert_eq!(
            active.notebook().page(p1).unwrap().layers.strokes.len(),
            1
        );
    }

    fn app_with_selected_stroke_on_page_1(ctx: &egui::Context) -> CadernoApp {
        use core_model::{CoverStyle, Notebook, NotebookId};

        let notebook = Notebook::new(
            NotebookId::new("nb-keyboard-clip"),
            "Atalhos Clipboard",
            CoverStyle::default(),
        );
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![notebook]));
        let mut app = CadernoApp::with_store(ctx, store);
        let id = app.library.summaries()[0].id.clone();
        let vm = app.library.open_notebook(&id).unwrap();
        app.active_notebook = Some(vm);
        let p1 = PageNumber::new(1).unwrap();
        let vm = app.active_notebook.as_mut().unwrap();
        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![
                StrokePoint { x: 20.0, y: 30.0, pressure: 1.0 },
                StrokePoint { x: 80.0, y: 60.0, pressure: 1.0 },
            ],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        app
    }

    fn run_shortcut_frame(
        ctx: &egui::Context,
        app: &mut CadernoApp,
        events: Vec<egui::Event>,
    ) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.handle_keyboard_shortcuts(ctx);
        });
    }

    fn key_v_released(ctrl: bool) -> egui::Event {
        let modifiers = egui::Modifiers {
            ctrl,
            command: ctrl,
            ..Default::default()
        };
        egui::Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn keyboard_shortcut_events_copy_and_paste_selection() {
        let ctx = egui::Context::default();
        let mut app = app_with_selected_stroke_on_page_1(&ctx);

        // O backend converte Ctrl+C em Event::Copy (sem Event::Key).
        run_shortcut_frame(&ctx, &mut app, vec![egui::Event::Copy]);
        assert!(
            app.active_notebook
                .as_ref()
                .unwrap()
                .has_clipboard_content()
        );

        // Ctrl+V com texto no clipboard do sistema chega como Event::Paste.
        run_shortcut_frame(
            &ctx,
            &mut app,
            vec![egui::Event::Paste("texto".to_string())],
        );
        assert!(app.active_transform.is_some());
        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(
            active.notebook().page(PageNumber::new(1).unwrap()).unwrap().layers.strokes.len(),
            2
        );

        // A libertação da tecla V não deve colar uma segunda vez.
        run_shortcut_frame(&ctx, &mut app, vec![key_v_released(false)]);
        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(
            active.notebook().page(PageNumber::new(1).unwrap()).unwrap().layers.strokes.len(),
            2
        );
    }

    #[test]
    fn keyboard_shortcut_ctrl_v_without_text_clipboard_pastes_on_key_release() {
        let ctx = egui::Context::default();
        let mut app = app_with_selected_stroke_on_page_1(&ctx);
        run_shortcut_frame(&ctx, &mut app, vec![egui::Event::Copy]);

        // Sem texto/imagem no clipboard do sistema, o egui-winit não emite Event::Paste
        // na pressão; apenas o evento de libertação da tecla V chega à aplicação.
        run_shortcut_frame(&ctx, &mut app, vec![key_v_released(true)]);
        assert!(app.active_transform.is_some());
        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(
            active.notebook().page(PageNumber::new(1).unwrap()).unwrap().layers.strokes.len(),
            2
        );

        // Uma libertação sem Ctrl não dispara colagem.
        app.active_transform = None;
        run_shortcut_frame(&ctx, &mut app, vec![key_v_released(false)]);
        let active = app.active_notebook.as_ref().unwrap();
        assert_eq!(
            active.notebook().page(PageNumber::new(1).unwrap()).unwrap().layers.strokes.len(),
            2
        );
    }

    #[test]
    fn split_text_with_urls_detects_external_links() {
        let parts = split_text_with_urls("Ver https://example.com e www.rust-lang.org agora.");
        assert_eq!(
            parts,
            vec![
                ("Ver ", false),
                ("https://example.com", true),
                (" e ", false),
                ("www.rust-lang.org", true),
                (" agora.", false),
            ]
        );
    }
}
