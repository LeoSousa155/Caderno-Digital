use std::sync::Arc;
use std::time::{Duration, Instant};

use core_model::{
    ColorRgba, ImageId, ModelError, Notebook, NotebookStore, PageImage, PageNumber, PaperPattern,
    Stroke, StrokeId, StrokePoint, TableElement, TableId, TextBlock, TextBlockId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageTurnDirection {
    Forward,
    Backward,
}

/// Estado da animação de abertura/fecho e virada de página do caderno.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BookAnimationState {
    Closed,
    /// Traz o caderno da estante à frente (progress: 0.0 -> 1.0).
    Opening {
        progress: f32,
    },
    Open,
    TurningPage {
        direction: PageTurnDirection,
        progress: f32,
    },
    Closing {
        progress: f32,
    },
}

/// Modo de funcionamento da borracha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EraserMode {
    /// Apaga o traço inteiro tocado pela borracha.
    WholeStroke,
    /// Apaga apenas a área sobreposta pelo pincel da borracha.
    Area,
}

/// Formas geométricas suportadas pela ferramenta de desenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Line,
    Rectangle,
    Circle,
    Arrow,
}

/// Ferramentas de escrita e seleção suportadas.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolKind {
    Pen {
        color: ColorRgba,
        width: f32,
    },
    Highlighter {
        color: ColorRgba,
        width: f32,
    },
    Eraser {
        radius: f32,
        mode: EraserMode,
    },
    Text {
        font_size: f32,
        color: ColorRgba,
        font_family: Option<String>,
        bold: bool,
        underline: bool,
        strikethrough: bool,
    },
    Shape {
        kind: ShapeKind,
        color: ColorRgba,
        width: f32,
        filled: bool,
    },
    Table {
        rows: usize,
        cols: usize,
        color: ColorRgba,
        stroke_width: f32,
    },
    RectSelect,
    LassoSelect,
    Move,
}

impl Default for ToolKind {
    fn default() -> Self {
        Self::Pen {
            color: ColorRgba::rgb(28, 42, 68), // Azul tinta clássica
            width: 2.2,
        }
    }
}

/// Estado da seleção atual numa página.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SelectionState {
    pub page: Option<PageNumber>,
    pub strokes: Vec<StrokeId>,
    pub texts: Vec<TextBlockId>,
    pub tables: Vec<TableId>,
    pub images: Vec<ImageId>,
}

impl SelectionState {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
            && self.texts.is_empty()
            && self.tables.is_empty()
            && self.images.is_empty()
    }

    pub fn clear(&mut self) {
        self.page = None;
        self.strokes.clear();
        self.texts.clear();
        self.tables.clear();
        self.images.clear();
    }
}

/// Conteúdo copiado da seleção atual para a área de transferência interna.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipboardContent {
    pub strokes: Vec<Stroke>,
    pub texts: Vec<TextBlock>,
    pub tables: Vec<TableElement>,
    pub images: Vec<PageImage>,
}

impl ClipboardContent {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
            && self.texts.is_empty()
            && self.tables.is_empty()
            && self.images.is_empty()
    }
}

/// Comandos/intenções enviados pela View para o `NotebookViewModel`.
#[derive(Debug, Clone, PartialEq)]
pub enum NotebookCommand {
    AdvanceAnimation {
        delta_progress: f32,
    },
    NextSpread,
    PreviousSpread,
    JumpToPage(PageNumber),
    SelectTool(ToolKind),
    CommitStroke {
        page: PageNumber,
        points: Vec<StrokePoint>,
    },
    EraseAt {
        page: PageNumber,
        x: f32,
        y: f32,
    },
    AddTextBox {
        page: PageNumber,
        x: f32,
        y: f32,
        width: f32,
        content: String,
    },
    UpdateTextBox {
        page: PageNumber,
        id: TextBlockId,
        content: String,
    },
    TransformTextBox {
        page: PageNumber,
        id: TextBlockId,
        x: f32,
        y: f32,
        width: f32,
        height: Option<f32>,
    },
    UpdateTextBoxStyle {
        page: PageNumber,
        id: TextBlockId,
        font_size: f32,
        font_family: Option<String>,
        bold: bool,
        underline: bool,
        strikethrough: bool,
        color: ColorRgba,
    },
    SelectTextBox {
        page: PageNumber,
        id: TextBlockId,
    },
    SelectByRect {
        page: PageNumber,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    },
    SelectByLasso {
        page: PageNumber,
        polygon: Vec<(f32, f32)>,
    },
    SelectAllOnPage(PageNumber),
    MoveSelection {
        dx: f32,
        dy: f32,
    },
    CopySelection,
    PasteClipboard {
        page: PageNumber,
    },
    DeleteSelection,
    ClearSelection,
    DeleteTextBox {
        page: PageNumber,
        id: TextBlockId,
    },
    RemoveEmptyTextBoxes(PageNumber),
    AddTable {
        page: PageNumber,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rows: usize,
        cols: usize,
        color: ColorRgba,
        stroke_width: f32,
    },
    ResizeTableDivider {
        page: PageNumber,
        id: TableId,
        is_col: bool,
        index: usize,
        delta: f32,
    },
    AddImage {
        page: PageNumber,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        png_bytes: Vec<u8>,
    },
    TransformImage {
        page: PageNumber,
        id: ImageId,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        rotation_rad: f32,
    },
    SelectImage {
        page: PageNumber,
        id: ImageId,
    },
    TransformSelection {
        page: PageNumber,
        center_x: f32,
        center_y: f32,
        dx: f32,
        dy: f32,
        scale_x: f32,
        scale_y: f32,
        angle_rad: f32,
    },
    Undo,
    Redo,
    SetGhostingEnabled(bool),
    SetGhostingOpacity(f32),
    SetPaperAge(f32),
    SetPaperNoise(f32),
    SetPaperPattern(PaperPattern),
    SetPaperLineSpacing(f32),
    SetPaperMarginEnabled(bool),
    SetPageTurnAnimation(bool),
    StartClosing,
    AddFavoriteColor(ColorRgba),
    RemoveFavoriteColor(ColorRgba),
    Save,
    /// Guarda sem apresentar feedback visual (usado pelo autosave).
    AutoSave,
}

#[derive(Debug, Clone, PartialEq)]
enum EditAction {
    AddStroke {
        page: PageNumber,
        stroke: Stroke,
    },
    ReplaceStrokes {
        page: PageNumber,
        removed: Vec<Stroke>,
        added: Vec<Stroke>,
    },
    AddTextBlock {
        page: PageNumber,
        block: TextBlock,
    },
    UpdateTextBlock {
        page: PageNumber,
        id: TextBlockId,
        old_content: String,
        new_content: String,
    },
    TransformTextBlock {
        page: PageNumber,
        id: TextBlockId,
        old_x: f32,
        old_y: f32,
        old_width: f32,
        old_height: Option<f32>,
        new_x: f32,
        new_y: f32,
        new_width: f32,
        new_height: Option<f32>,
    },
    UpdateTextBlockStyle {
        page: PageNumber,
        id: TextBlockId,
        old_font_size: f32,
        old_font_family: Option<String>,
        old_bold: bool,
        old_underline: bool,
        old_strikethrough: bool,
        old_color: ColorRgba,
        new_font_size: f32,
        new_font_family: Option<String>,
        new_bold: bool,
        new_underline: bool,
        new_strikethrough: bool,
        new_color: ColorRgba,
    },
    MoveMixed {
        page: PageNumber,
        strokes: Vec<StrokeId>,
        texts: Vec<TextBlockId>,
        tables: Vec<TableId>,
        images: Vec<ImageId>,
        dx: f32,
        dy: f32,
    },
    DeleteMixed {
        page: PageNumber,
        strokes: Vec<Stroke>,
        texts: Vec<TextBlock>,
        tables: Vec<TableElement>,
        images: Vec<PageImage>,
    },
    AddMixed {
        page: PageNumber,
        strokes: Vec<Stroke>,
        texts: Vec<TextBlock>,
        tables: Vec<TableElement>,
        images: Vec<PageImage>,
    },
    AddTable {
        page: PageNumber,
        table: TableElement,
    },
    UpdateTableDims {
        page: PageNumber,
        id: TableId,
        old_cols: Vec<f32>,
        old_rows: Vec<f32>,
        new_cols: Vec<f32>,
        new_rows: Vec<f32>,
    },
    AddImage {
        page: PageNumber,
        image: PageImage,
    },
    TransformImage {
        page: PageNumber,
        id: ImageId,
        old_rect: (f32, f32, f32, f32, f32),
        new_rect: (f32, f32, f32, f32, f32),
    },
    ReplaceSelectedGeometry {
        page: PageNumber,
        old_strokes: Vec<Stroke>,
        new_strokes: Vec<Stroke>,
        old_texts: Vec<TextBlock>,
        new_texts: Vec<TextBlock>,
        old_tables: Vec<TableElement>,
        new_tables: Vec<TableElement>,
        old_images: Vec<PageImage>,
        new_images: Vec<PageImage>,
    },
}

/// Detecta se um traço corresponde à assinatura exata de uma seta gerada por `generate_shape_points`.
pub fn is_arrow_stroke(stroke: &Stroke) -> bool {
    if stroke.points.len() != 5 {
        return false;
    }
    let tip = stroke.points[1];
    let back_to_tip = stroke.points[3];
    (tip.x - back_to_tip.x).abs() < 0.01 && (tip.y - back_to_tip.y).abs() < 0.01
}

/// Gera os pontos vetoriais de uma forma geométrica entre `start` e `end`.
pub fn generate_shape_points(
    kind: ShapeKind,
    start: (f32, f32),
    end: (f32, f32),
) -> Vec<StrokePoint> {
    let pt = |x: f32, y: f32| StrokePoint {
        x,
        y,
        pressure: 1.0,
    };
    match kind {
        ShapeKind::Line => vec![pt(start.0, start.1), pt(end.0, end.1)],
        ShapeKind::Rectangle => vec![
            pt(start.0, start.1),
            pt(end.0, start.1),
            pt(end.0, end.1),
            pt(start.0, end.1),
            pt(start.0, start.1),
        ],
        ShapeKind::Circle => {
            let cx = (start.0 + end.0) * 0.5;
            let cy = (start.1 + end.1) * 0.5;
            let rx = (end.0 - start.0).abs() * 0.5;
            let ry = (end.1 - start.1).abs() * 0.5;
            let steps = 48;
            (0..=steps)
                .map(|i| {
                    let angle = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    pt(cx + rx * angle.cos(), cy + ry * angle.sin())
                })
                .collect()
        }
        ShapeKind::Arrow => {
            let dx = end.0 - start.0;
            let dy = end.1 - start.1;
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let ux = dx / len;
            let uy = dy / len;
            let head_len = (len * 0.22).clamp(8.0, 22.0);
            let wing = head_len * 0.55;
            let bx = end.0 - ux * head_len;
            let by = end.1 - uy * head_len;
            let px = -uy * wing;
            let py = ux * wing;
            vec![
                pt(start.0, start.1),
                pt(end.0, end.1),
                pt(bx + px, by + py),
                pt(end.0, end.1),
                pt(bx - px, by - py),
            ]
        }
    }
}

/// Teste ponto-em-polígono (ray casting) para a ferramenta de seleção de laço.
pub fn point_in_polygon(x: f32, y: f32, polygon: &[(f32, f32)]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let (xi, yi) = polygon[i];
        let (xj, yj) = polygon[j];
        let intersects =
            ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / ((yj - yi) + f32::EPSILON) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Suaviza pontos de um traço usando interpolação Catmull-Rom para eliminar segmentos retos.
pub fn smooth_stroke_points(points: &[StrokePoint], subdivisions: usize) -> Vec<(f32, f32)> {
    if points.len() <= 2 || subdivisions == 0 {
        return points.iter().map(|p| (p.x, p.y)).collect();
    }

    let mut result = Vec::with_capacity((points.len() - 1) * subdivisions + 1);
    for i in 0..(points.len() - 1) {
        let p0 = if i == 0 { points[0] } else { points[i - 1] };
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = if i + 2 < points.len() {
            points[i + 2]
        } else {
            points[points.len() - 1]
        };

        for step in 0..subdivisions {
            let t = step as f32 / subdivisions as f32;
            let t2 = t * t;
            let t3 = t2 * t;

            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            result.push((x, y));
        }
    }
    let last = points[points.len() - 1];
    result.push((last.x, last.y));
    result
}

/// ViewModel do caderno aberto em vista dupla.
pub struct NotebookViewModel {
    notebook: Notebook,
    store: Arc<dyn NotebookStore>,
    active_spread: (PageNumber, PageNumber),
    animation: BookAnimationState,
    active_tool: ToolKind,
    favorite_colors: Vec<ColorRgba>,
    selection: SelectionState,
    clipboard: ClipboardContent,
    last_created_text_id: Option<TextBlockId>,
    page_turn_animation_enabled: bool,
    undo_stack: Vec<EditAction>,
    redo_stack: Vec<EditAction>,
    next_stroke_id: u64,
    next_text_id: u64,
    next_table_id: u64,
    next_image_id: u64,
    dirty: bool,
    dirty_since: Option<Instant>,
    save_feedback_until: Option<Instant>,
}

impl NotebookViewModel {
    /// Abre o caderno trazendo-o à frente diretamente no par da `last_edited_page`.
    pub fn open(notebook: Notebook, store: Arc<dyn NotebookStore>) -> Self {
        Self::open_with_animation(notebook, store, true)
    }

    pub fn open_with_animation(
        mut notebook: Notebook,
        store: Arc<dyn NotebookStore>,
        animate_open: bool,
    ) -> Self {
        let spread = notebook.ensure_pair_for_page(notebook.last_edited_page);
        let next_stroke_id = notebook
            .pages
            .iter()
            .flat_map(|p| p.layers.strokes.iter().map(|s| s.id.0))
            .max()
            .unwrap_or(0)
            + 1;
        let next_text_id = notebook
            .pages
            .iter()
            .flat_map(|p| p.layers.text_blocks.iter().map(|t| t.id.0))
            .max()
            .unwrap_or(0)
            + 1;
        let next_table_id = notebook
            .pages
            .iter()
            .flat_map(|p| p.layers.tables.iter().map(|t| t.id.0))
            .max()
            .unwrap_or(0)
            + 1;
        let next_image_id = notebook
            .pages
            .iter()
            .flat_map(|p| p.layers.images.iter().map(|i| i.id.0))
            .max()
            .unwrap_or(0)
            + 1;

        Self {
            notebook,
            store,
            active_spread: spread,
            animation: if animate_open {
                BookAnimationState::Opening { progress: 0.0 }
            } else {
                BookAnimationState::Open
            },
            active_tool: ToolKind::default(),
            favorite_colors: vec![
                ColorRgba::rgb(28, 42, 68),   // Azul tinta
                ColorRgba::rgb(24, 24, 28),   // Preto
                ColorRgba::rgb(168, 38, 38),  // Vermelho
                ColorRgba::rgb(34, 108, 64),  // Verde
                ColorRgba::rgb(108, 52, 131), // Roxo
            ],
            selection: SelectionState::default(),
            clipboard: ClipboardContent::default(),
            last_created_text_id: None,
            page_turn_animation_enabled: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_stroke_id,
            next_text_id,
            next_table_id,
            next_image_id,
            dirty: false,
            dirty_since: None,
            save_feedback_until: None,
        }
    }

    /// Indica se existem alterações ainda não guardadas em disco.
    pub fn has_unsaved_changes(&self) -> bool {
        self.dirty
    }

    /// Tempo decorrido desde a última alteração, se houver alterações por guardar.
    pub fn unsaved_duration(&self, now: Instant) -> Option<Duration> {
        if self.dirty {
            self.dirty_since
                .map(|since| now.saturating_duration_since(since))
        } else {
            None
        }
    }

    /// Verdadeiro quando há alterações por guardar e já passou o período de inatividade.
    pub fn should_autosave(&self, now: Instant, idle: Duration) -> bool {
        self.dirty
            && self
                .dirty_since
                .is_some_and(|since| now.saturating_duration_since(since) >= idle)
    }

    /// Verdadeiro durante a janela em que o feedback verde de "guardado" deve aparecer.
    pub fn save_feedback_active(&self) -> bool {
        self.save_feedback_until
            .is_some_and(|until| Instant::now() < until)
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
        self.save_feedback_until = None;
    }

    fn mark_clean(&mut self) {
        self.dirty = false;
        self.dirty_since = None;
    }

    pub fn notebook(&self) -> &Notebook {
        &self.notebook
    }

    pub fn active_spread(&self) -> (PageNumber, PageNumber) {
        self.active_spread
    }

    pub fn animation(&self) -> BookAnimationState {
        self.animation
    }

    pub fn active_tool(&self) -> &ToolKind {
        &self.active_tool
    }

    pub fn favorite_colors(&self) -> &[ColorRgba] {
        &self.favorite_colors
    }

    pub fn selection(&self) -> &SelectionState {
        &self.selection
    }

    /// Indica se existe uma seleção copiada pronta a colar noutra página.
    pub fn has_clipboard_content(&self) -> bool {
        !self.clipboard.is_empty()
    }

    pub fn clipboard(&self) -> &ClipboardContent {
        &self.clipboard
    }

    pub fn take_last_created_text_id(&mut self) -> Option<TextBlockId> {
        self.last_created_text_id.take()
    }

    pub fn page_turn_animation_enabled(&self) -> bool {
        self.page_turn_animation_enabled
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn dispatch(&mut self, cmd: NotebookCommand) -> Result<(), ModelError> {
        match cmd {
            NotebookCommand::AdvanceAnimation { delta_progress } => {
                self.advance_animation(delta_progress);
            }
            NotebookCommand::NextSpread => {
                let next_left_val = self.active_spread.1.get() + 1;
                if let Some(target) = PageNumber::new(next_left_val) {
                    self.active_spread = self.notebook.ensure_pair_for_page(target);
                    self.selection.clear();
                    if self.page_turn_animation_enabled {
                        self.animation = BookAnimationState::TurningPage {
                            direction: PageTurnDirection::Forward,
                            progress: 0.0,
                        };
                    }
                }
            }
            NotebookCommand::PreviousSpread => {
                let left_val = self.active_spread.0.get();
                if left_val > 2 {
                    if let Some(target) = PageNumber::new(left_val - 2) {
                        self.active_spread = self.notebook.ensure_pair_for_page(target);
                        self.selection.clear();
                        if self.page_turn_animation_enabled {
                            self.animation = BookAnimationState::TurningPage {
                                direction: PageTurnDirection::Backward,
                                progress: 0.0,
                            };
                        }
                    }
                }
            }
            NotebookCommand::JumpToPage(page) => {
                self.active_spread = self.notebook.ensure_pair_for_page(page);
                self.selection.clear();
            }
            NotebookCommand::SelectTool(tool) => {
                self.active_tool = tool;
            }
            NotebookCommand::CommitStroke { page, points } => {
                if points.is_empty() {
                    return Ok(());
                }
                let smooth = !matches!(self.active_tool, ToolKind::Shape { .. });
                let (color, width, is_highlighter, filled) = match &self.active_tool {
                    ToolKind::Pen { color, width } => (*color, *width, false, false),
                    ToolKind::Highlighter { color, width } => (*color, *width, true, false),
                    ToolKind::Shape {
                        color,
                        width,
                        filled,
                        ..
                    } => (*color, *width, false, *filled),
                    _ => (ColorRgba::rgb(28, 42, 68), 2.2, false, false),
                };
                let stroke = Stroke {
                    id: StrokeId(self.next_stroke_id),
                    color,
                    width,
                    smooth,
                    is_highlighter,
                    filled,
                    points,
                };
                self.next_stroke_id += 1;
                self.apply_action(EditAction::AddStroke { page, stroke });
                self.notebook.mark_page_edited(page);
                self.mark_dirty();
            }
            NotebookCommand::EraseAt { page, x, y } => {
                let (radius, mode) = match &self.active_tool {
                    ToolKind::Eraser { radius, mode } => (*radius, *mode),
                    _ => (14.0, EraserMode::Area),
                };
                let (removed, added) = match mode {
                    EraserMode::WholeStroke => {
                        (self.remove_strokes_near(page, x, y, radius), Vec::new())
                    }
                    EraserMode::Area => self.erase_area_at(page, x, y, radius),
                };
                if !removed.is_empty() || !added.is_empty() {
                    self.undo_stack.push(EditAction::ReplaceStrokes {
                        page,
                        removed,
                        added,
                    });
                    self.redo_stack.clear();
                    self.notebook.mark_page_edited(page);
                    self.mark_dirty();
                }
            }
            NotebookCommand::AddTextBox {
                page,
                x,
                y,
                width,
                content,
            } => {
                let (font_size, color, font_family, bold, underline, strikethrough) =
                    match &self.active_tool {
                        ToolKind::Text {
                            font_size,
                            color,
                            font_family,
                            bold,
                            underline,
                            strikethrough,
                        } => (
                            *font_size,
                            *color,
                            font_family.clone(),
                            *bold,
                            *underline,
                            *strikethrough,
                        ),
                        _ => (16.0, ColorRgba::rgb(35, 35, 35), None, false, false, false),
                    };
                let id = TextBlockId(self.next_text_id);
                self.next_text_id += 1;
                let block = TextBlock {
                    id,
                    x,
                    y,
                    width,
                    height: None,
                    content,
                    font_size,
                    font_family,
                    bold,
                    underline,
                    strikethrough,
                    color,
                };
                self.last_created_text_id = Some(id);
                self.apply_action(EditAction::AddTextBlock { page, block });
                self.notebook.mark_page_edited(page);
                self.mark_dirty();
            }
            NotebookCommand::UpdateTextBox { page, id, content } => {
                if content.trim().is_empty() {
                    let _ = self.dispatch(NotebookCommand::DeleteTextBox { page, id });
                    return Ok(());
                }
                let old_content = self
                    .notebook
                    .page(page)
                    .and_then(|p| p.layers.text_blocks.iter().find(|t| t.id == id))
                    .map(|t| t.content.clone());
                if let Some(old) = old_content {
                    if old != content {
                        self.apply_action(EditAction::UpdateTextBlock {
                            page,
                            id,
                            old_content: old,
                            new_content: content,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::TransformTextBox {
                page,
                id,
                x,
                y,
                width,
                height,
            } => {
                let old = self
                    .notebook
                    .page(page)
                    .and_then(|p| p.layers.text_blocks.iter().find(|t| t.id == id))
                    .map(|t| (t.x, t.y, t.width, t.height));
                if let Some((old_x, old_y, old_width, old_height)) = old {
                    let clamped_w = width.max(60.0);
                    let clamped_h = height.map(|h| h.max(24.0));
                    if (old_x - x).abs() > 0.01
                        || (old_y - y).abs() > 0.01
                        || (old_width - clamped_w).abs() > 0.01
                        || old_height != clamped_h
                    {
                        self.apply_action(EditAction::TransformTextBlock {
                            page,
                            id,
                            old_x,
                            old_y,
                            old_width,
                            old_height,
                            new_x: x,
                            new_y: y,
                            new_width: clamped_w,
                            new_height: clamped_h,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::UpdateTextBoxStyle {
                page,
                id,
                font_size,
                font_family,
                bold,
                underline,
                strikethrough,
                color,
            } => {
                let old = self
                    .notebook
                    .page(page)
                    .and_then(|p| p.layers.text_blocks.iter().find(|t| t.id == id))
                    .map(|t| {
                        (
                            t.font_size,
                            t.font_family.clone(),
                            t.bold,
                            t.underline,
                            t.strikethrough,
                            t.color,
                        )
                    });
                if let Some((old_fs, old_ff, old_b, old_u, old_s, old_c)) = old {
                    if (old_fs - font_size).abs() > 0.01
                        || old_ff != font_family
                        || old_b != bold
                        || old_u != underline
                        || old_s != strikethrough
                        || old_c != color
                    {
                        self.apply_action(EditAction::UpdateTextBlockStyle {
                            page,
                            id,
                            old_font_size: old_fs,
                            old_font_family: old_ff,
                            old_bold: old_b,
                            old_underline: old_u,
                            old_strikethrough: old_s,
                            old_color: old_c,
                            new_font_size: font_size,
                            new_font_family: font_family,
                            new_bold: bold,
                            new_underline: underline,
                            new_strikethrough: strikethrough,
                            new_color: color,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::SelectTextBox { page, id } => {
                self.selection = SelectionState {
                    page: Some(page),
                    strokes: Vec::new(),
                    texts: vec![id],
                    tables: Vec::new(),
                    images: Vec::new(),
                };
            }
            NotebookCommand::SelectByRect {
                page,
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                let (lx, rx) = (min_x.min(max_x), min_x.max(max_x));
                let (ty, by) = (min_y.min(max_y), min_y.max(max_y));
                let mut strokes = Vec::new();
                let mut texts = Vec::new();
                let mut tables = Vec::new();
                let mut images = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    for s in &p.layers.strokes {
                        if s.points
                            .iter()
                            .any(|pt| pt.x >= lx && pt.x <= rx && pt.y >= ty && pt.y <= by)
                        {
                            strokes.push(s.id);
                        }
                    }
                    for t in &p.layers.text_blocks {
                        if t.content.trim().is_empty() {
                            continue;
                        }
                        let tx2 = t.x + t.width;
                        let ty2 = t.y + t.font_size * 1.6;
                        if t.x <= rx && tx2 >= lx && t.y <= by && ty2 >= ty {
                            texts.push(t.id);
                        }
                    }
                    for tbl in &p.layers.tables {
                        let tx2 = tbl.x + tbl.total_width();
                        let ty2 = tbl.y + tbl.total_height();
                        if tbl.x <= rx && tx2 >= lx && tbl.y <= by && ty2 >= ty {
                            tables.push(tbl.id);
                        }
                    }
                    for img in &p.layers.images {
                        let ix2 = img.x + img.width;
                        let iy2 = img.y + img.height;
                        if img.x <= rx && ix2 >= lx && img.y <= by && iy2 >= ty {
                            images.push(img.id);
                        }
                    }
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                    tables,
                    images,
                };
            }
            NotebookCommand::SelectByLasso { page, polygon } => {
                let mut strokes = Vec::new();
                let mut texts = Vec::new();
                let mut tables = Vec::new();
                let mut images = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    for s in &p.layers.strokes {
                        if s.points
                            .iter()
                            .any(|pt| point_in_polygon(pt.x, pt.y, &polygon))
                        {
                            strokes.push(s.id);
                        }
                    }
                    for t in &p.layers.text_blocks {
                        if t.content.trim().is_empty() {
                            continue;
                        }
                        let cx = t.x + t.width * 0.25;
                        let cy = t.y + t.font_size * 0.6;
                        if point_in_polygon(t.x, t.y, &polygon)
                            || point_in_polygon(cx, cy, &polygon)
                        {
                            texts.push(t.id);
                        }
                    }
                    for tbl in &p.layers.tables {
                        let cx = tbl.x + tbl.total_width() * 0.5;
                        let cy = tbl.y + tbl.total_height() * 0.5;
                        if point_in_polygon(cx, cy, &polygon) {
                            tables.push(tbl.id);
                        }
                    }
                    for img in &p.layers.images {
                        let cx = img.x + img.width * 0.5;
                        let cy = img.y + img.height * 0.5;
                        if point_in_polygon(cx, cy, &polygon) {
                            images.push(img.id);
                        }
                    }
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                    tables,
                    images,
                };
            }
            NotebookCommand::SelectAllOnPage(page) => {
                if let Some(p) = self.notebook.page_mut(page) {
                    p.layers.text_blocks.retain(|t| !t.content.trim().is_empty());
                }
                let mut strokes = Vec::new();
                let mut texts = Vec::new();
                let mut tables = Vec::new();
                let mut images = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    strokes = p.layers.strokes.iter().map(|s| s.id).collect();
                    texts = p.layers.text_blocks.iter().map(|t| t.id).collect();
                    tables = p.layers.tables.iter().map(|t| t.id).collect();
                    images = p.layers.images.iter().map(|i| i.id).collect();
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                    tables,
                    images,
                };
            }
            NotebookCommand::MoveSelection { dx, dy } => {
                if let Some(page) = self.selection.page {
                    if (dx.abs() > 0.01 || dy.abs() > 0.01) && !self.selection.is_empty() {
                        let strokes = self.selection.strokes.clone();
                        let texts = self.selection.texts.clone();
                        let tables = self.selection.tables.clone();
                        let images = self.selection.images.clone();
                        self.apply_action(EditAction::MoveMixed {
                            page,
                            strokes,
                            texts,
                            tables,
                            images,
                            dx,
                            dy,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::CopySelection => {
                if let Some(page) = self.selection.page {
                    if let Some(p) = self.notebook.page(page) {
                        let strokes = p
                            .layers
                            .strokes
                            .iter()
                            .filter(|s| self.selection.strokes.contains(&s.id))
                            .cloned()
                            .collect::<Vec<_>>();
                        let texts = p
                            .layers
                            .text_blocks
                            .iter()
                            .filter(|t| self.selection.texts.contains(&t.id))
                            .cloned()
                            .collect::<Vec<_>>();
                        let tables = p
                            .layers
                            .tables
                            .iter()
                            .filter(|t| self.selection.tables.contains(&t.id))
                            .cloned()
                            .collect::<Vec<_>>();
                        let images = p
                            .layers
                            .images
                            .iter()
                            .filter(|i| self.selection.images.contains(&i.id))
                            .cloned()
                            .collect::<Vec<_>>();
                        let content = ClipboardContent {
                            strokes,
                            texts,
                            tables,
                            images,
                        };
                        if !content.is_empty() {
                            self.clipboard = content;
                        }
                    }
                }
            }
            NotebookCommand::PasteClipboard { page } => {
                if self.clipboard.is_empty() {
                    return Ok(());
                }
                self.notebook.ensure_pair_for_page(page);
                let mut new_strokes = Vec::with_capacity(self.clipboard.strokes.len());
                for mut stroke in self.clipboard.strokes.clone() {
                    stroke.id = StrokeId(self.next_stroke_id);
                    self.next_stroke_id += 1;
                    new_strokes.push(stroke);
                }
                let mut new_texts = Vec::with_capacity(self.clipboard.texts.len());
                for mut text in self.clipboard.texts.clone() {
                    text.id = TextBlockId(self.next_text_id);
                    self.next_text_id += 1;
                    new_texts.push(text);
                }
                let mut new_tables = Vec::with_capacity(self.clipboard.tables.len());
                for mut table in self.clipboard.tables.clone() {
                    table.id = TableId(self.next_table_id);
                    self.next_table_id += 1;
                    new_tables.push(table);
                }
                let mut new_images = Vec::with_capacity(self.clipboard.images.len());
                for mut image in self.clipboard.images.clone() {
                    image.id = ImageId(self.next_image_id);
                    self.next_image_id += 1;
                    new_images.push(image);
                }
                if new_strokes.is_empty()
                    && new_texts.is_empty()
                    && new_tables.is_empty()
                    && new_images.is_empty()
                {
                    return Ok(());
                }
                let selection = SelectionState {
                    page: Some(page),
                    strokes: new_strokes.iter().map(|s| s.id).collect(),
                    texts: new_texts.iter().map(|t| t.id).collect(),
                    tables: new_tables.iter().map(|t| t.id).collect(),
                    images: new_images.iter().map(|i| i.id).collect(),
                };
                self.apply_action(EditAction::AddMixed {
                    page,
                    strokes: new_strokes,
                    texts: new_texts,
                    tables: new_tables,
                    images: new_images,
                });
                self.selection = selection;
                self.notebook.mark_page_edited(page);
                self.mark_dirty();
            }
            NotebookCommand::DeleteSelection => {
                if let Some(page) = self.selection.page {
                    let sel_strokes = self.selection.strokes.clone();
                    let sel_texts = self.selection.texts.clone();
                    let sel_tables = self.selection.tables.clone();
                    let sel_images = self.selection.images.clone();
                    if !sel_strokes.is_empty()
                        || !sel_texts.is_empty()
                        || !sel_tables.is_empty()
                        || !sel_images.is_empty()
                    {
                        let mut removed_strokes = Vec::new();
                        let mut removed_texts = Vec::new();
                        let mut removed_tables = Vec::new();
                        let mut removed_images = Vec::new();
                        if let Some(p) = self.notebook.page_mut(page) {
                            let mut kept_s = Vec::with_capacity(p.layers.strokes.len());
                            for s in p.layers.strokes.drain(..) {
                                if sel_strokes.contains(&s.id) {
                                    removed_strokes.push(s);
                                } else {
                                    kept_s.push(s);
                                }
                            }
                            p.layers.strokes = kept_s;

                            let mut kept_t = Vec::with_capacity(p.layers.text_blocks.len());
                            for t in p.layers.text_blocks.drain(..) {
                                if sel_texts.contains(&t.id) {
                                    removed_texts.push(t);
                                } else {
                                    kept_t.push(t);
                                }
                            }
                            p.layers.text_blocks = kept_t;

                            let mut kept_tbl = Vec::with_capacity(p.layers.tables.len());
                            for tbl in p.layers.tables.drain(..) {
                                if sel_tables.contains(&tbl.id) {
                                    removed_tables.push(tbl);
                                } else {
                                    kept_tbl.push(tbl);
                                }
                            }
                            p.layers.tables = kept_tbl;

                            let mut kept_img = Vec::with_capacity(p.layers.images.len());
                            for img in p.layers.images.drain(..) {
                                if sel_images.contains(&img.id) {
                                    removed_images.push(img);
                                } else {
                                    kept_img.push(img);
                                }
                            }
                            p.layers.images = kept_img;
                        }
                        if !removed_strokes.is_empty()
                            || !removed_texts.is_empty()
                            || !removed_tables.is_empty()
                            || !removed_images.is_empty()
                        {
                            self.undo_stack.push(EditAction::DeleteMixed {
                                page,
                                strokes: removed_strokes,
                                texts: removed_texts,
                                tables: removed_tables,
                                images: removed_images,
                            });
                            self.redo_stack.clear();
                            self.notebook.mark_page_edited(page);
                            self.mark_dirty();
                        }
                        self.selection.clear();
                    }
                }
            }
            NotebookCommand::DeleteTextBox { page, id } => {
                if let Some(p) = self.notebook.page_mut(page) {
                    p.layers.text_blocks.retain(|t| t.id != id);
                }
                self.selection.texts.retain(|tid| *tid != id);
                self.mark_dirty();
            }
            NotebookCommand::RemoveEmptyTextBoxes(page) => {
                if let Some(p) = self.notebook.page_mut(page) {
                    let before = p.layers.text_blocks.len();
                    p.layers.text_blocks.retain(|t| !t.content.trim().is_empty());
                    if p.layers.text_blocks.len() != before {
                        self.selection.texts.retain(|tid| {
                            p.layers.text_blocks.iter().any(|b| b.id == *tid)
                        });
                    }
                }
            }
            NotebookCommand::AddTable {
                page,
                x,
                y,
                width,
                height,
                rows,
                cols,
                color,
                stroke_width,
            } => {
                let rows = rows.clamp(1, 20);
                let cols = cols.clamp(1, 20);
                let col_w = (width.max(40.0)) / cols as f32;
                let row_h = (height.max(30.0)) / rows as f32;
                let table = TableElement {
                    id: TableId(self.next_table_id),
                    x,
                    y,
                    col_widths: vec![col_w; cols],
                    row_heights: vec![row_h; rows],
                    color,
                    stroke_width: stroke_width.max(0.8),
                };
                self.next_table_id += 1;
                self.apply_action(EditAction::AddTable { page, table });
                self.notebook.mark_page_edited(page);
                self.mark_dirty();
            }
            NotebookCommand::ResizeTableDivider {
                page,
                id,
                is_col,
                index,
                delta,
            } => {
                let existing = self
                    .notebook
                    .page(page)
                    .and_then(|p| p.layers.tables.iter().find(|t| t.id == id))
                    .map(|t| (t.col_widths.clone(), t.row_heights.clone()));
                if let Some((old_cols, old_rows)) = existing {
                    let mut new_cols = old_cols.clone();
                    let mut new_rows = old_rows.clone();
                    let min_cell = 18.0f32;
                    if is_col && index < new_cols.len() {
                        if index + 1 < new_cols.len() {
                            let max_d = (new_cols[index + 1] - min_cell).max(0.0);
                            let min_d = -(new_cols[index] - min_cell).max(0.0);
                            let d = delta.clamp(min_d, max_d);
                            new_cols[index] += d;
                            new_cols[index + 1] -= d;
                        } else {
                            new_cols[index] = (new_cols[index] + delta).max(min_cell);
                        }
                    } else if !is_col && index < new_rows.len() {
                        if index + 1 < new_rows.len() {
                            let max_d = (new_rows[index + 1] - min_cell).max(0.0);
                            let min_d = -(new_rows[index] - min_cell).max(0.0);
                            let d = delta.clamp(min_d, max_d);
                            new_rows[index] += d;
                            new_rows[index + 1] -= d;
                        } else {
                            new_rows[index] = (new_rows[index] + delta).max(min_cell);
                        }
                    }
                    if new_cols != old_cols || new_rows != old_rows {
                        self.apply_action(EditAction::UpdateTableDims {
                            page,
                            id,
                            old_cols,
                            old_rows,
                            new_cols,
                            new_rows,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::AddImage {
                page,
                x,
                y,
                width,
                height,
                png_bytes,
            } => {
                if png_bytes.is_empty() {
                    return Ok(());
                }
                let id = ImageId(self.next_image_id);
                self.next_image_id += 1;
                let image = PageImage {
                    id,
                    x,
                    y,
                    width: width.max(24.0),
                    height: height.max(24.0),
                    rotation_rad: 0.0,
                    png_bytes,
                };
                self.apply_action(EditAction::AddImage { page, image });
                self.selection = SelectionState {
                    page: Some(page),
                    strokes: Vec::new(),
                    texts: Vec::new(),
                    tables: Vec::new(),
                    images: vec![id],
                };
                self.notebook.mark_page_edited(page);
                self.mark_dirty();
            }
            NotebookCommand::SelectImage { page, id } => {
                self.selection = SelectionState {
                    page: Some(page),
                    strokes: Vec::new(),
                    texts: Vec::new(),
                    tables: Vec::new(),
                    images: vec![id],
                };
            }
            NotebookCommand::TransformImage {
                page,
                id,
                x,
                y,
                width,
                height,
                rotation_rad,
            } => {
                let old_rect = self
                    .notebook
                    .page(page)
                    .and_then(|p| p.layers.images.iter().find(|i| i.id == id))
                    .map(|i| (i.x, i.y, i.width, i.height, i.rotation_rad));
                if let Some(old_rect) = old_rect {
                    let new_rect = (x, y, width.max(24.0), height.max(24.0), rotation_rad);
                    if old_rect != new_rect {
                        self.apply_action(EditAction::TransformImage {
                            page,
                            id,
                            old_rect,
                            new_rect,
                        });
                        self.notebook.mark_page_edited(page);
                        self.mark_dirty();
                    }
                }
            }
            NotebookCommand::TransformSelection {
                page,
                center_x,
                center_y,
                dx,
                dy,
                scale_x,
                scale_y,
                angle_rad,
            } => {
                let sel_strokes = self.selection.strokes.clone();
                let sel_texts = self.selection.texts.clone();
                let sel_tables = self.selection.tables.clone();
                let sel_images = self.selection.images.clone();
                if sel_strokes.is_empty()
                    && sel_texts.is_empty()
                    && sel_tables.is_empty()
                    && sel_images.is_empty()
                {
                    return Ok(());
                }
                let cos_a = angle_rad.cos();
                let sin_a = angle_rad.sin();
                let tx_pt = |px: f32, py: f32| -> (f32, f32) {
                    let rx = (px - center_x) * scale_x;
                    let ry = (py - center_y) * scale_y;
                    (
                        center_x + rx * cos_a - ry * sin_a + dx,
                        center_y + rx * sin_a + ry * cos_a + dy,
                    )
                };
                let mut old_strokes = Vec::new();
                let mut new_strokes = Vec::new();
                let mut old_texts = Vec::new();
                let mut new_texts = Vec::new();
                let mut old_tables = Vec::new();
                let mut new_tables = Vec::new();
                let mut old_images = Vec::new();
                let mut new_images = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    for s in &p.layers.strokes {
                        if sel_strokes.contains(&s.id) {
                            old_strokes.push(s.clone());
                            let mut ns = s.clone();
                            for pt in &mut ns.points {
                                let (nx, ny) = tx_pt(pt.x, pt.y);
                                pt.x = nx;
                                pt.y = ny;
                            }
                            new_strokes.push(ns);
                        }
                    }
                    for t in &p.layers.text_blocks {
                        if sel_texts.contains(&t.id) {
                            old_texts.push(t.clone());
                            let mut nt = t.clone();
                            let (nx, ny) = tx_pt(t.x, t.y);
                            nt.x = nx;
                            nt.y = ny;
                            nt.width = (nt.width * scale_x.abs()).max(40.0);
                            if let Some(h) = nt.height {
                                nt.height = Some((h * scale_y.abs()).max(20.0));
                            }
                            new_texts.push(nt);
                        }
                    }
                    for tbl in &p.layers.tables {
                        if sel_tables.contains(&tbl.id) {
                            old_tables.push(tbl.clone());
                            let mut nt = tbl.clone();
                            let old_w = tbl.total_width();
                            let old_h = tbl.total_height();
                            let (ncx, ncy) =
                                tx_pt(tbl.x + old_w * 0.5, tbl.y + old_h * 0.5);
                            let sx_abs = scale_x.abs().max(0.05);
                            let sy_abs = scale_y.abs().max(0.05);
                            let new_w = (old_w * sx_abs).max(20.0);
                            let new_h = (old_h * sy_abs).max(20.0);
                            nt.col_widths = tbl
                                .col_widths
                                .iter()
                                .map(|w| (w * sx_abs).max(4.0))
                                .collect();
                            nt.row_heights = tbl
                                .row_heights
                                .iter()
                                .map(|h| (h * sy_abs).max(4.0))
                                .collect();
                            nt.x = ncx - new_w * 0.5;
                            nt.y = ncy - new_h * 0.5;
                            new_tables.push(nt);
                        }
                    }
                    for img in &p.layers.images {
                        if sel_images.contains(&img.id) {
                            old_images.push(img.clone());
                            let mut ni = img.clone();
                            let icx = img.x + img.width * 0.5;
                            let icy = img.y + img.height * 0.5;
                            let (ncx, ncy) = tx_pt(icx, icy);
                            ni.width = (img.width * scale_x.abs()).max(24.0);
                            ni.height = (img.height * scale_y.abs()).max(24.0);
                            ni.x = ncx - ni.width * 0.5;
                            ni.y = ncy - ni.height * 0.5;
                            ni.rotation_rad = img.rotation_rad + angle_rad;
                            new_images.push(ni);
                        }
                    }
                }
                if !old_strokes.is_empty()
                    || !old_texts.is_empty()
                    || !old_tables.is_empty()
                    || !old_images.is_empty()
                {
                    self.apply_action(EditAction::ReplaceSelectedGeometry {
                        page,
                        old_strokes,
                        new_strokes,
                        old_texts,
                        new_texts,
                        old_tables,
                        new_tables,
                        old_images,
                        new_images,
                    });
                    self.notebook.mark_page_edited(page);
                    self.mark_dirty();
                }
            }
            NotebookCommand::ClearSelection => {
                self.selection.clear();
            }
            NotebookCommand::Undo => {
                if let Some(action) = self.undo_stack.pop() {
                    let inverse = self.revert_action(&action);
                    self.redo_stack.push(inverse);
                    self.selection.clear();
                    self.mark_dirty();
                }
            }
            NotebookCommand::Redo => {
                if let Some(action) = self.redo_stack.pop() {
                    self.apply_action_without_clearing_redo(action);
                    self.selection.clear();
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetGhostingEnabled(enabled) => {
                if self.notebook.ghosting.enabled != enabled {
                    self.notebook.ghosting.enabled = enabled;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetGhostingOpacity(opacity) => {
                let next = opacity.clamp(0.0, 0.35);
                if (self.notebook.ghosting.opacity - next).abs() > f32::EPSILON {
                    self.notebook.ghosting.opacity = next;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPaperAge(age) => {
                let next = age.clamp(0.0, 1.0);
                if (self.notebook.paper_style.paper_age - next).abs() > f32::EPSILON {
                    self.notebook.paper_style.paper_age = next;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPaperNoise(noise) => {
                let next = noise.clamp(0.0, 1.0);
                if (self.notebook.paper_style.paper_noise - next).abs() > f32::EPSILON {
                    self.notebook.paper_style.paper_noise = next;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPaperPattern(pattern) => {
                if self.notebook.paper_style.pattern != pattern {
                    self.notebook.paper_style.pattern = pattern;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPaperLineSpacing(spacing) => {
                let next = spacing.clamp(12.0, 48.0);
                if (self.notebook.paper_style.line_spacing - next).abs() > f32::EPSILON {
                    self.notebook.paper_style.line_spacing = next;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPaperMarginEnabled(enabled) => {
                let next = if enabled {
                    Some(ColorRgba::rgba(196, 92, 92, 160))
                } else {
                    None
                };
                if self.notebook.paper_style.margin_color != next {
                    self.notebook.paper_style.margin_color = next;
                    self.mark_dirty();
                }
            }
            NotebookCommand::SetPageTurnAnimation(enabled) => {
                self.page_turn_animation_enabled = enabled;
            }
            NotebookCommand::StartClosing => {
                self.animation = BookAnimationState::Closing { progress: 0.0 };
            }
            NotebookCommand::AddFavoriteColor(color) => {
                if !self.favorite_colors.contains(&color) {
                    self.favorite_colors.push(color);
                }
            }
            NotebookCommand::RemoveFavoriteColor(color) => {
                self.favorite_colors.retain(|c| c != &color);
            }
            NotebookCommand::Save => {
                self.store.save(&self.notebook)?;
                self.mark_clean();
                self.save_feedback_until = Some(Instant::now() + Duration::from_millis(2200));
            }
            NotebookCommand::AutoSave => {
                self.store.save(&self.notebook)?;
                self.mark_clean();
            }
        }
        Ok(())
    }

    fn advance_animation(&mut self, delta: f32) {
        let step = delta.max(0.0);
        match self.animation {
            BookAnimationState::Opening { progress } => {
                let next = progress + step;
                self.animation = if next >= 1.0 {
                    BookAnimationState::Open
                } else {
                    BookAnimationState::Opening { progress: next }
                };
            }
            BookAnimationState::TurningPage {
                direction,
                progress,
            } => {
                let next = progress + step;
                self.animation = if next >= 1.0 {
                    BookAnimationState::Open
                } else {
                    BookAnimationState::TurningPage {
                        direction,
                        progress: next,
                    }
                };
            }
            BookAnimationState::Closing { progress } => {
                let next = progress + step;
                self.animation = if next >= 1.0 {
                    BookAnimationState::Closed
                } else {
                    BookAnimationState::Closing { progress: next }
                };
            }
            BookAnimationState::Closed | BookAnimationState::Open => {}
        }
    }

    fn apply_action(&mut self, action: EditAction) {
        self.redo_stack.clear();
        self.apply_action_without_clearing_redo(action);
    }

    fn apply_action_without_clearing_redo(&mut self, action: EditAction) {
        match &action {
            EditAction::AddStroke { page, stroke } => {
                self.notebook.ensure_pair_for_page(*page);
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.strokes.push(stroke.clone());
                }
            }
            EditAction::ReplaceStrokes {
                page,
                removed,
                added,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !removed.iter().any(|r| r.id == s.id));
                    p.layers.strokes.extend(added.iter().cloned());
                }
            }
            EditAction::AddTextBlock { page, block } => {
                self.notebook.ensure_pair_for_page(*page);
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.text_blocks.push(block.clone());
                }
            }
            EditAction::UpdateTextBlock {
                page,
                id,
                new_content,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.content = new_content.clone();
                    }
                }
            }
            EditAction::TransformTextBlock {
                page,
                id,
                new_x,
                new_y,
                new_width,
                new_height,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.x = *new_x;
                        t.y = *new_y;
                        t.width = *new_width;
                        t.height = *new_height;
                    }
                }
            }
            EditAction::UpdateTextBlockStyle {
                page,
                id,
                new_font_size,
                new_font_family,
                new_bold,
                new_underline,
                new_strikethrough,
                new_color,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.font_size = *new_font_size;
                        t.font_family = new_font_family.clone();
                        t.bold = *new_bold;
                        t.underline = *new_underline;
                        t.strikethrough = *new_strikethrough;
                        t.color = *new_color;
                    }
                }
            }
            EditAction::MoveMixed {
                page,
                strokes,
                texts,
                tables,
                images,
                dx,
                dy,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    for s in &mut p.layers.strokes {
                        if strokes.contains(&s.id) {
                            for pt in &mut s.points {
                                pt.x += *dx;
                                pt.y += *dy;
                            }
                        }
                    }
                    for t in &mut p.layers.text_blocks {
                        if texts.contains(&t.id) {
                            t.x += *dx;
                            t.y += *dy;
                        }
                    }
                    for tbl in &mut p.layers.tables {
                        if tables.contains(&tbl.id) {
                            tbl.x += *dx;
                            tbl.y += *dy;
                        }
                    }
                    for img in &mut p.layers.images {
                        if images.contains(&img.id) {
                            img.x += *dx;
                            img.y += *dy;
                        }
                    }
                }
            }
            EditAction::DeleteMixed {
                page,
                strokes,
                texts,
                tables,
                images,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !strokes.iter().any(|r| r.id == s.id));
                    p.layers
                        .text_blocks
                        .retain(|t| !texts.iter().any(|r| r.id == t.id));
                    p.layers
                        .tables
                        .retain(|tbl| !tables.iter().any(|r| r.id == tbl.id));
                    p.layers
                        .images
                        .retain(|img| !images.iter().any(|r| r.id == img.id));
                }
            }
            EditAction::AddMixed {
                page,
                strokes,
                texts,
                tables,
                images,
            } => {
                self.notebook.ensure_pair_for_page(*page);
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.strokes.extend(strokes.iter().cloned());
                    p.layers.text_blocks.extend(texts.iter().cloned());
                    p.layers.tables.extend(tables.iter().cloned());
                    p.layers.images.extend(images.iter().cloned());
                }
            }
            EditAction::AddTable { page, table } => {
                self.notebook.ensure_pair_for_page(*page);
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.tables.push(table.clone());
                }
            }
            EditAction::UpdateTableDims {
                page,
                id,
                new_cols,
                new_rows,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(tbl) = p.layers.tables.iter_mut().find(|t| t.id == *id) {
                        tbl.col_widths = new_cols.clone();
                        tbl.row_heights = new_rows.clone();
                    }
                }
            }
            EditAction::AddImage { page, image } => {
                self.notebook.ensure_pair_for_page(*page);
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.images.push(image.clone());
                }
            }
            EditAction::TransformImage {
                page,
                id,
                new_rect: (x, y, w, h, rot),
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(img) = p.layers.images.iter_mut().find(|i| i.id == *id) {
                        img.x = *x;
                        img.y = *y;
                        img.width = *w;
                        img.height = *h;
                        img.rotation_rad = *rot;
                    }
                }
            }
            EditAction::ReplaceSelectedGeometry {
                page,
                new_strokes,
                new_texts,
                new_tables,
                new_images,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    for ns in new_strokes {
                        if let Some(s) = p.layers.strokes.iter_mut().find(|s| s.id == ns.id) {
                            *s = ns.clone();
                        }
                    }
                    for nt in new_texts {
                        if let Some(t) = p.layers.text_blocks.iter_mut().find(|t| t.id == nt.id) {
                            *t = nt.clone();
                        }
                    }
                    for nt in new_tables {
                        if let Some(t) = p.layers.tables.iter_mut().find(|t| t.id == nt.id) {
                            *t = nt.clone();
                        }
                    }
                    for ni in new_images {
                        if let Some(i) = p.layers.images.iter_mut().find(|i| i.id == ni.id) {
                            *i = ni.clone();
                        }
                    }
                }
            }
        }
        self.undo_stack.push(action);
    }

    fn revert_action(&mut self, action: &EditAction) -> EditAction {
        match action {
            EditAction::AddStroke { page, stroke } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.strokes.retain(|s| s.id != stroke.id);
                }
                action.clone()
            }
            EditAction::ReplaceStrokes {
                page,
                removed,
                added,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !added.iter().any(|a| a.id == s.id));
                    p.layers.strokes.extend(removed.iter().cloned());
                }
                action.clone()
            }
            EditAction::AddTextBlock { page, block } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.text_blocks.retain(|b| b.id != block.id);
                }
                action.clone()
            }
            EditAction::UpdateTextBlock {
                page,
                id,
                old_content,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.content = old_content.clone();
                    }
                }
                action.clone()
            }
            EditAction::TransformTextBlock {
                page,
                id,
                old_x,
                old_y,
                old_width,
                old_height,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.x = *old_x;
                        t.y = *old_y;
                        t.width = *old_width;
                        t.height = *old_height;
                    }
                }
                action.clone()
            }
            EditAction::UpdateTextBlockStyle {
                page,
                id,
                old_font_size,
                old_font_family,
                old_bold,
                old_underline,
                old_strikethrough,
                old_color,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(t) = p.layers.text_blocks.iter_mut().find(|b| b.id == *id) {
                        t.font_size = *old_font_size;
                        t.font_family = old_font_family.clone();
                        t.bold = *old_bold;
                        t.underline = *old_underline;
                        t.strikethrough = *old_strikethrough;
                        t.color = *old_color;
                    }
                }
                action.clone()
            }
            EditAction::MoveMixed {
                page,
                strokes,
                texts,
                tables,
                images,
                dx,
                dy,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    for s in &mut p.layers.strokes {
                        if strokes.contains(&s.id) {
                            for pt in &mut s.points {
                                pt.x -= *dx;
                                pt.y -= *dy;
                            }
                        }
                    }
                    for t in &mut p.layers.text_blocks {
                        if texts.contains(&t.id) {
                            t.x -= *dx;
                            t.y -= *dy;
                        }
                    }
                    for tbl in &mut p.layers.tables {
                        if tables.contains(&tbl.id) {
                            tbl.x -= *dx;
                            tbl.y -= *dy;
                        }
                    }
                    for img in &mut p.layers.images {
                        if images.contains(&img.id) {
                            img.x -= *dx;
                            img.y -= *dy;
                        }
                    }
                }
                action.clone()
            }
            EditAction::DeleteMixed {
                page,
                strokes,
                texts,
                tables,
                images,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.strokes.extend(strokes.iter().cloned());
                    p.layers.text_blocks.extend(texts.iter().cloned());
                    p.layers.tables.extend(tables.iter().cloned());
                    p.layers.images.extend(images.iter().cloned());
                }
                action.clone()
            }
            EditAction::AddMixed {
                page,
                strokes,
                texts,
                tables,
                images,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !strokes.iter().any(|a| a.id == s.id));
                    p.layers
                        .text_blocks
                        .retain(|t| !texts.iter().any(|a| a.id == t.id));
                    p.layers
                        .tables
                        .retain(|t| !tables.iter().any(|a| a.id == t.id));
                    p.layers
                        .images
                        .retain(|i| !images.iter().any(|a| a.id == i.id));
                }
                action.clone()
            }
            EditAction::AddTable { page, table } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.tables.retain(|t| t.id != table.id);
                }
                action.clone()
            }
            EditAction::UpdateTableDims {
                page,
                id,
                old_cols,
                old_rows,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(tbl) = p.layers.tables.iter_mut().find(|t| t.id == *id) {
                        tbl.col_widths = old_cols.clone();
                        tbl.row_heights = old_rows.clone();
                    }
                }
                action.clone()
            }
            EditAction::AddImage { page, image } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.images.retain(|i| i.id != image.id);
                }
                action.clone()
            }
            EditAction::TransformImage {
                page,
                id,
                old_rect: (x, y, w, h, rot),
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    if let Some(img) = p.layers.images.iter_mut().find(|i| i.id == *id) {
                        img.x = *x;
                        img.y = *y;
                        img.width = *w;
                        img.height = *h;
                        img.rotation_rad = *rot;
                    }
                }
                action.clone()
            }
            EditAction::ReplaceSelectedGeometry {
                page,
                old_strokes,
                old_texts,
                old_tables,
                old_images,
                ..
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    for os in old_strokes {
                        if let Some(s) = p.layers.strokes.iter_mut().find(|s| s.id == os.id) {
                            *s = os.clone();
                        }
                    }
                    for ot in old_texts {
                        if let Some(t) = p.layers.text_blocks.iter_mut().find(|t| t.id == ot.id) {
                            *t = ot.clone();
                        }
                    }
                    for ot in old_tables {
                        if let Some(t) = p.layers.tables.iter_mut().find(|t| t.id == ot.id) {
                            *t = ot.clone();
                        }
                    }
                    for oi in old_images {
                        if let Some(i) = p.layers.images.iter_mut().find(|i| i.id == oi.id) {
                            *i = oi.clone();
                        }
                    }
                }
                action.clone()
            }
        }
    }

    fn remove_strokes_near(
        &mut self,
        page: PageNumber,
        x: f32,
        y: f32,
        radius: f32,
    ) -> Vec<Stroke> {
        let r2 = radius * radius;
        let Some(p) = self.notebook.page_mut(page) else {
            return Vec::new();
        };
        let mut kept = Vec::with_capacity(p.layers.strokes.len());
        let mut removed = Vec::new();
        for stroke in p.layers.strokes.drain(..) {
            let hit = stroke.points.iter().any(|pt| {
                let dx = pt.x - x;
                let dy = pt.y - y;
                dx * dx + dy * dy <= r2
            });
            if hit {
                removed.push(stroke);
            } else {
                kept.push(stroke);
            }
        }
        p.layers.strokes = kept;
        removed
    }

    fn erase_area_at(
        &mut self,
        page: PageNumber,
        x: f32,
        y: f32,
        radius: f32,
    ) -> (Vec<Stroke>, Vec<Stroke>) {
        let r2 = radius * radius;
        let mut next_id = self.next_stroke_id;

        let Some(p) = self.notebook.page_mut(page) else {
            return (Vec::new(), Vec::new());
        };

        let mut kept = Vec::with_capacity(p.layers.strokes.len());
        let mut removed = Vec::new();
        let mut added = Vec::new();

        let is_inside = |pt: StrokePoint| -> bool {
            let dx = pt.x - x;
            let dy = pt.y - y;
            dx * dx + dy * dy <= r2
        };

        let lerp_pt = |a: StrokePoint, b: StrokePoint, t: f32| StrokePoint {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
            pressure: a.pressure + (b.pressure - a.pressure) * t,
        };

        // Interseção exata segmento-círculo no intervalo (0, 1)
        let segment_hits = |a: StrokePoint, b: StrokePoint| -> (Option<f32>, Option<f32>) {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let fx = a.x - x;
            let fy = a.y - y;
            let aa = dx * dx + dy * dy;
            if aa < 1e-6 {
                return (None, None);
            }
            let bb = 2.0 * (fx * dx + fy * dy);
            let cc = fx * fx + fy * fy - r2;
            let disc = bb * bb - 4.0 * aa * cc;
            if disc <= 0.0 {
                return (None, None);
            }
            let sqrt_d = disc.sqrt();
            let t1 = (-bb - sqrt_d) / (2.0 * aa);
            let t2 = (-bb + sqrt_d) / (2.0 * aa);
            (
                (t1 > 0.0 && t1 < 1.0).then_some(t1),
                (t2 > 0.0 && t2 < 1.0).then_some(t2),
            )
        };

        for stroke in p.layers.strokes.drain(..) {
            // Para curvas suaves, pré-suavizamos apenas se o segmento for longo, preservando os pontos originais;
            // usando interseção exata segmento-círculo, não degradamos curvas em segmentos retos.
            let pts = &stroke.points;
            let mut any_hit = pts.iter().any(|&pt| is_inside(pt));
            if !any_hit && pts.len() >= 2 {
                any_hit = pts.windows(2).any(|w| {
                    let (t1, t2) = segment_hits(w[0], w[1]);
                    t1.is_some() || t2.is_some()
                });
            }

            if !any_hit {
                kept.push(stroke);
                continue;
            }

            let mut fragments: Vec<Stroke> = Vec::new();
            let mut current_run: Vec<StrokePoint> = Vec::new();

            if pts.len() == 1 {
                // Ponto único dentro do círculo é simplesmente apagado
            } else {
                if !is_inside(pts[0]) {
                    current_run.push(pts[0]);
                }
                for w in pts.windows(2) {
                    let a = w[0];
                    let b = w[1];
                    let a_in = is_inside(a);
                    let b_in = is_inside(b);
                    let (t1, t2) = segment_hits(a, b);

                    match (a_in, b_in) {
                        (false, false) => {
                            if let (Some(enter), Some(exit)) = (t1, t2) {
                                current_run.push(lerp_pt(a, b, enter));
                                if current_run.len() >= 2 {
                                    fragments.push(Stroke {
                                        id: StrokeId(next_id),
                                        color: stroke.color,
                                        width: stroke.width,
                                        smooth: stroke.smooth,
                                        is_highlighter: stroke.is_highlighter,
                                        filled: false,
                                        points: std::mem::take(&mut current_run),
                                    });
                                    next_id += 1;
                                } else {
                                    current_run.clear();
                                }
                                current_run.push(lerp_pt(a, b, exit));
                            }
                            current_run.push(b);
                        }
                        (false, true) => {
                            if let Some(enter) = t1.or(t2) {
                                current_run.push(lerp_pt(a, b, enter));
                            }
                            if !current_run.is_empty() {
                                fragments.push(Stroke {
                                    id: StrokeId(next_id),
                                    color: stroke.color,
                                    width: stroke.width,
                                    smooth: stroke.smooth,
                                    is_highlighter: stroke.is_highlighter,
                                    filled: false,
                                    points: std::mem::take(&mut current_run),
                                });
                                next_id += 1;
                            }
                        }
                        (true, false) => {
                            if let Some(exit) = t2.or(t1) {
                                current_run.push(lerp_pt(a, b, exit));
                            }
                            current_run.push(b);
                        }
                        (true, true) => {}
                    }
                }
                if !current_run.is_empty() {
                    fragments.push(Stroke {
                        id: StrokeId(next_id),
                        color: stroke.color,
                        width: stroke.width,
                        smooth: stroke.smooth,
                        is_highlighter: stroke.is_highlighter,
                        filled: false,
                        points: current_run,
                    });
                    next_id += 1;
                }
            }

            removed.push(stroke);
            for frag in fragments {
                added.push(frag.clone());
                kept.push(frag);
            }
        }

        p.layers.strokes = kept;
        self.next_stroke_id = next_id;
        (removed, added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_model::{CoverStyle, InMemoryNotebookStore, NotebookId};

    #[test]
    fn dirty_tracking_autosave_and_save_feedback_work() {
        let nb = Notebook::new(
            NotebookId::new("nb-dirty"),
            "Guardar",
            CoverStyle::default(),
        );
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![nb.clone()]));
        let mut vm = NotebookViewModel::open(nb, store.clone());
        assert!(!vm.has_unsaved_changes());
        assert!(!vm.save_feedback_active());

        vm.dispatch(NotebookCommand::SetPaperAge(0.9)).unwrap();
        assert!(vm.has_unsaved_changes());
        assert!(vm.unsaved_duration(Instant::now()).is_some());
        assert!(!vm.should_autosave(Instant::now(), Duration::from_secs(30)));

        vm.dispatch(NotebookCommand::AutoSave).unwrap();
        assert!(!vm.has_unsaved_changes());
        assert!(!vm.save_feedback_active());
        assert!((store.load_all().unwrap()[0].paper_style.paper_age - 0.9).abs() < 1e-6);

        vm.dispatch(NotebookCommand::SetPaperAge(0.2)).unwrap();
        assert!(vm.has_unsaved_changes());
        vm.dispatch(NotebookCommand::Save).unwrap();
        assert!(!vm.has_unsaved_changes());
        assert!(vm.save_feedback_active());

        // Nova alteração limpa o feedback de guardado e volta a marcar como sujo.
        vm.dispatch(NotebookCommand::SetPaperAge(0.4)).unwrap();
        assert!(vm.has_unsaved_changes());
        assert!(!vm.save_feedback_active());
    }

    #[test]
    fn smooth_stroke_points_subdivides_curves_and_keeps_endpoints() {
        let pts = vec![
            StrokePoint {
                x: 0.0,
                y: 0.0,
                pressure: 1.0,
            },
            StrokePoint {
                x: 20.0,
                y: 30.0,
                pressure: 1.0,
            },
            StrokePoint {
                x: 50.0,
                y: 10.0,
                pressure: 1.0,
            },
        ];
        let smoothed = smooth_stroke_points(&pts, 4);
        assert_eq!(smoothed.len(), 9);
        assert_eq!(smoothed.first().copied(), Some((0.0, 0.0)));
        assert_eq!(smoothed.last().copied(), Some((50.0, 10.0)));
    }

    #[test]
    fn rect_lasso_select_all_and_delete_selection_work_with_undo() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-sel"),
            "Seleção",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();

        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![StrokePoint {
                x: 20.0,
                y: 20.0,
                pressure: 1.0,
            }],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::AddTextBox {
            page: p1,
            x: 100.0,
            y: 100.0,
            width: 80.0,
            content: "Olá".into(),
        })
        .unwrap();

        // Rect select apenas no traço (20,20)
        vm.dispatch(NotebookCommand::SelectByRect {
            page: p1,
            min_x: 10.0,
            min_y: 10.0,
            max_x: 40.0,
            max_y: 40.0,
        })
        .unwrap();
        assert_eq!(vm.selection().strokes.len(), 1);
        assert_eq!(vm.selection().texts.len(), 0);

        // Lasso select apenas no texto (100,100)
        vm.dispatch(NotebookCommand::SelectByLasso {
            page: p1,
            polygon: vec![(90.0, 90.0), (200.0, 90.0), (200.0, 150.0), (90.0, 150.0)],
        })
        .unwrap();
        assert_eq!(vm.selection().strokes.len(), 0);
        assert_eq!(vm.selection().texts.len(), 1);

        // Ctrl+A seleciona tudo e Delete apaga ambos (com Undo)
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        assert_eq!(vm.selection().strokes.len(), 1);
        assert_eq!(vm.selection().texts.len(), 1);

        vm.dispatch(NotebookCommand::DeleteSelection).unwrap();
        assert!(vm.notebook().page(p1).unwrap().layers.strokes.is_empty());
        assert!(
            vm.notebook()
                .page(p1)
                .unwrap()
                .layers
                .text_blocks
                .is_empty()
        );

        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 1);
        assert_eq!(vm.notebook().page(p1).unwrap().layers.text_blocks.len(), 1);
    }

    #[test]
    fn area_eraser_splits_stroke_and_supports_undo() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-area"),
            "Borracha Área",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();

        let line = generate_shape_points(ShapeKind::Line, (0.0, 0.0), (100.0, 0.0));
        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: line,
        })
        .unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 1);

        vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
            radius: 12.0,
            mode: EraserMode::Area,
        }))
        .unwrap();
        vm.dispatch(NotebookCommand::EraseAt {
            page: p1,
            x: 50.0,
            y: 0.0,
        })
        .unwrap();

        // A linha deve ser partida em 2 fragmentos (antes e depois de x=50)
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 2);

        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 1);
    }

    #[test]
    fn move_selection_and_transform_text_box_support_undo() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-move"),
            "Mover",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();

        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![StrokePoint {
                x: 10.0,
                y: 10.0,
                pressure: 1.0,
            }],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::AddTextBox {
            page: p1,
            x: 20.0,
            y: 20.0,
            width: 120.0,
            content: "Texto".into(),
        })
        .unwrap();
        let tid = vm.take_last_created_text_id().unwrap();

        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        vm.dispatch(NotebookCommand::MoveSelection { dx: 15.0, dy: 25.0 })
            .unwrap();
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.strokes[0].points[0].x,
            25.0
        );
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].y,
            45.0
        );

        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.strokes[0].points[0].x,
            10.0
        );
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].y,
            20.0
        );

        vm.dispatch(NotebookCommand::TransformTextBox {
            page: p1,
            id: tid,
            x: 50.0,
            y: 60.0,
            width: 240.0,
            height: Some(90.0),
        })
        .unwrap();
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].width,
            240.0
        );
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].height,
            Some(90.0)
        );
        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].width,
            120.0
        );
        assert_eq!(
            vm.notebook().page(p1).unwrap().layers.text_blocks[0].height,
            None
        );
    }

    #[test]
    fn highlighter_table_image_transform_and_empty_text_cleanup_work() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-new-tools"),
            "Ferramentas",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();

        // Highlighter
        vm.dispatch(NotebookCommand::SelectTool(ToolKind::Highlighter {
            color: ColorRgba::rgba(255, 238, 88, 95),
            width: 18.0,
        }))
        .unwrap();
        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![
                StrokePoint { x: 10.0, y: 10.0, pressure: 1.0 },
                StrokePoint { x: 80.0, y: 10.0, pressure: 1.0 },
            ],
        })
        .unwrap();
        assert!(vm.notebook().page(p1).unwrap().layers.strokes[0].is_highlighter);

        // Filled shape
        vm.dispatch(NotebookCommand::SelectTool(ToolKind::Shape {
            kind: ShapeKind::Rectangle,
            color: ColorRgba::rgb(20, 40, 200),
            width: 2.0,
            filled: true,
        }))
        .unwrap();
        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: generate_shape_points(ShapeKind::Rectangle, (20.0, 20.0), (60.0, 60.0)),
        })
        .unwrap();
        assert!(vm.notebook().page(p1).unwrap().layers.strokes[1].filled);

        // Arrow symmetry signature
        let arrow = Stroke {
            id: StrokeId(99),
            color: ColorRgba::rgb(0, 0, 0),
            width: 2.0,
            smooth: false,
            is_highlighter: false,
            filled: false,
            points: generate_shape_points(ShapeKind::Arrow, (0.0, 0.0), (100.0, 50.0)),
        };
        assert!(is_arrow_stroke(&arrow));
        let tip = arrow.points[1];
        let d1 = ((arrow.points[2].x - tip.x).powi(2) + (arrow.points[2].y - tip.y).powi(2)).sqrt();
        let d2 = ((arrow.points[4].x - tip.x).powi(2) + (arrow.points[4].y - tip.y).powi(2)).sqrt();
        assert!((d1 - d2).abs() < 0.01);

        // Table add & divider resize
        vm.dispatch(NotebookCommand::AddTable {
            page: p1,
            x: 10.0,
            y: 100.0,
            width: 180.0,
            height: 90.0,
            rows: 3,
            cols: 3,
            color: ColorRgba::rgb(0, 0, 0),
            stroke_width: 1.5,
        })
        .unwrap();
        let tbl_id = vm.notebook().page(p1).unwrap().layers.tables[0].id;
        vm.dispatch(NotebookCommand::ResizeTableDivider {
            page: p1,
            id: tbl_id,
            is_col: true,
            index: 0,
            delta: 10.0,
        })
        .unwrap();
        assert!((vm.notebook().page(p1).unwrap().layers.tables[0].col_widths[0] - 70.0).abs() < 0.01);
        assert!((vm.notebook().page(p1).unwrap().layers.tables[0].col_widths[1] - 50.0).abs() < 0.01);

        // Image add & transform
        vm.dispatch(NotebookCommand::AddImage {
            page: p1,
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 80.0,
            png_bytes: vec![1, 2, 3],
        })
        .unwrap();
        let img_id = vm.notebook().page(p1).unwrap().layers.images[0].id;
        vm.dispatch(NotebookCommand::TransformImage {
            page: p1,
            id: img_id,
            x: 30.0,
            y: 40.0,
            width: 150.0,
            height: 120.0,
            rotation_rad: 0.5,
        })
        .unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.images[0].width, 150.0);
        assert!((vm.notebook().page(p1).unwrap().layers.images[0].rotation_rad - 0.5).abs() < 0.001);

        // Empty text box cleanup
        vm.dispatch(NotebookCommand::AddTextBox {
            page: p1,
            x: 50.0,
            y: 50.0,
            width: 100.0,
            content: "   ".into(),
        })
        .unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.text_blocks.len(), 1);
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.text_blocks.len(), 0);

        // Transform selection (move + scale + rotate) with undo
        vm.dispatch(NotebookCommand::TransformSelection {
            page: p1,
            center_x: 45.0,
            center_y: 10.0,
            dx: 20.0,
            dy: 0.0,
            scale_x: 2.0,
            scale_y: 1.0,
            angle_rad: 0.0,
        })
        .unwrap();
        assert!((vm.notebook().page(p1).unwrap().layers.strokes[0].points[0].x - (-5.0)).abs() < 0.01);
        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert!((vm.notebook().page(p1).unwrap().layers.strokes[0].points[0].x - 10.0).abs() < 0.01);
    }

    #[test]
    fn copy_selection_to_clipboard_and_paste_on_another_page_with_undo() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-clip"),
            "Clipboard",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();
        let p3 = PageNumber::new(3).unwrap();

        vm.dispatch(NotebookCommand::CommitStroke {
            page: p1,
            points: vec![
                StrokePoint { x: 10.0, y: 10.0, pressure: 1.0 },
                StrokePoint { x: 60.0, y: 40.0, pressure: 1.0 },
            ],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::AddTextBox {
            page: p1,
            x: 40.0,
            y: 80.0,
            width: 150.0,
            content: "Copiar".into(),
        })
        .unwrap();
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        vm.dispatch(NotebookCommand::CopySelection).unwrap();
        assert!(vm.has_clipboard_content());
        assert_eq!(vm.clipboard().strokes.len(), 1);
        assert_eq!(vm.clipboard().texts.len(), 1);

        vm.dispatch(NotebookCommand::PasteClipboard { page: p3 }).unwrap();
        let page3 = vm.notebook().page(p3).unwrap();
        assert_eq!(page3.layers.strokes.len(), 1);
        assert_eq!(page3.layers.text_blocks.len(), 1);
        assert_eq!(page3.layers.strokes[0].points[0].x, 10.0);
        assert_eq!(page3.layers.text_blocks[0].content, "Copiar");
        // Novos IDs para não colidirem com a origem.
        assert_ne!(page3.layers.strokes[0].id, vm.notebook().page(p1).unwrap().layers.strokes[0].id);
        assert_ne!(page3.layers.text_blocks[0].id, vm.notebook().page(p1).unwrap().layers.text_blocks[0].id);
        assert_eq!(vm.selection().page, Some(p3));
        assert_eq!(vm.selection().strokes.len(), 1);

        // Undo remove apenas o conteúdo colado.
        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert!(vm.notebook().page(p3).unwrap().layers.strokes.is_empty());
        assert!(vm.notebook().page(p3).unwrap().layers.text_blocks.is_empty());
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 1);
    }

    #[test]
    fn copy_and_paste_selection_includes_tables_and_images_with_fresh_ids() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-clip-mixed"),
            "Clipboard Misto",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();
        let p4 = PageNumber::new(4).unwrap();

        vm.dispatch(NotebookCommand::AddTable {
            page: p1,
            x: 20.0,
            y: 30.0,
            width: 200.0,
            height: 120.0,
            rows: 2,
            cols: 3,
            color: ColorRgba::rgb(10, 20, 30),
            stroke_width: 1.5,
        })
        .unwrap();
        vm.dispatch(NotebookCommand::AddImage {
            page: p1,
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 80.0,
            png_bytes: vec![1, 2, 3],
        })
        .unwrap();
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        assert!(vm.selection().tables.len() == 1);
        assert!(vm.selection().images.len() == 1);

        vm.dispatch(NotebookCommand::CopySelection).unwrap();
        assert_eq!(vm.clipboard().tables.len(), 1);
        assert_eq!(vm.clipboard().images.len(), 1);

        vm.dispatch(NotebookCommand::PasteClipboard { page: p4 }).unwrap();
        let p4_orig_table = vm.notebook().page(p1).unwrap().layers.tables[0].id;
        let p4_orig_image = vm.notebook().page(p1).unwrap().layers.images[0].id;
        let page4 = vm.notebook().page(p4).unwrap();
        assert_eq!(page4.layers.tables.len(), 1);
        assert_eq!(page4.layers.images.len(), 1);
        assert_ne!(page4.layers.tables[0].id, p4_orig_table);
        assert_ne!(page4.layers.images[0].id, p4_orig_image);
        assert_eq!(page4.layers.images[0].png_bytes, vec![1, 2, 3]);
        assert_eq!(page4.layers.tables[0].row_heights.len(), 2);
        assert_eq!(page4.layers.tables[0].col_widths.len(), 3);

        // Colar novamente gera IDs distintos entre si.
        vm.dispatch(NotebookCommand::PasteClipboard { page: p4 }).unwrap();
        let page4 = vm.notebook().page(p4).unwrap();
        assert_eq!(page4.layers.tables.len(), 2);
        assert_ne!(page4.layers.tables[0].id, page4.layers.tables[1].id);
        assert_ne!(page4.layers.images[0].id, page4.layers.images[1].id);

        // Redo/Undo funcionam com AddMixed.
        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(vm.notebook().page(p4).unwrap().layers.tables.len(), 1);
        vm.dispatch(NotebookCommand::Redo).unwrap();
        assert_eq!(vm.notebook().page(p4).unwrap().layers.tables.len(), 2);
    }

    #[test]
    fn copy_without_selection_and_paste_with_empty_clipboard_are_no_ops() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-clip-empty"),
            "Clipboard Vazio",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();
        vm.dispatch(NotebookCommand::CopySelection).unwrap();
        assert!(!vm.has_clipboard_content());
        vm.dispatch(NotebookCommand::PasteClipboard { page: p1 }).unwrap();
        assert!(vm.notebook().page(p1).unwrap().layers.strokes.is_empty());
    }

    #[test]
    fn transform_selection_of_table_scales_position_and_undoes() {
        let store = Arc::new(InMemoryNotebookStore::with_notebooks(vec![Notebook::new(
            NotebookId::new("nb-transform-table"),
            "Transformar Tabela",
            CoverStyle::default(),
        )]));
        let mut vm = NotebookViewModel::open(store.load_all().unwrap().pop().unwrap(), store);
        let p1 = PageNumber::new(1).unwrap();
        vm.dispatch(NotebookCommand::AddTable {
            page: p1,
            x: 20.0,
            y: 30.0,
            width: 200.0,
            height: 120.0,
            rows: 2,
            cols: 3,
            color: ColorRgba::rgb(10, 20, 30),
            stroke_width: 1.5,
        })
        .unwrap();
        vm.dispatch(NotebookCommand::SelectAllOnPage(p1)).unwrap();
        assert_eq!(vm.selection().tables.len(), 1);

        vm.dispatch(NotebookCommand::TransformSelection {
            page: p1,
            center_x: 120.0,
            center_y: 90.0,
            dx: 10.0,
            dy: 20.0,
            scale_x: 1.5,
            scale_y: 2.0,
            angle_rad: 0.0,
        })
        .unwrap();
        let table = &vm.notebook().page(p1).unwrap().layers.tables[0];
        assert!((table.x - (-20.0)).abs() < 0.01);
        assert!((table.y - (-10.0)).abs() < 0.01);
        assert!((table.total_width() - 300.0).abs() < 0.5);
        assert!((table.total_height() - 240.0).abs() < 0.5);
        assert!((table.col_widths[0] * 3.0 - 300.0).abs() < 0.5);
        assert!((table.row_heights[0] * 2.0 - 240.0).abs() < 0.5);

        vm.dispatch(NotebookCommand::Undo).unwrap();
        let restored = &vm.notebook().page(p1).unwrap().layers.tables[0];
        assert!((restored.x - 20.0).abs() < 0.01);
        assert!((restored.y - 30.0).abs() < 0.01);
        assert!((restored.total_width() - 200.0).abs() < 0.5);
        assert!((restored.total_height() - 120.0).abs() < 0.5);

        vm.dispatch(NotebookCommand::Redo).unwrap();
        let redone = &vm.notebook().page(p1).unwrap().layers.tables[0];
        assert!((redone.total_width() - 300.0).abs() < 0.5);
    }
}
