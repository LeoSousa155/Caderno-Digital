use std::sync::Arc;

use core_model::{
    ColorRgba, ModelError, Notebook, NotebookStore, PageNumber, PaperPattern, Stroke, StrokeId,
    StrokePoint, TextBlock, TextBlockId,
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
    Opening { progress: f32 },
    Open,
    TurningPage {
        direction: PageTurnDirection,
        progress: f32,
    },
    Closing { progress: f32 },
}

/// Ferramentas de escrita e seleção suportadas.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolKind {
    Pen { color: ColorRgba, width: f32 },
    Eraser { radius: f32 },
    Text {
        font_size: f32,
        color: ColorRgba,
        font_family: Option<String>,
        bold: bool,
        underline: bool,
        strikethrough: bool,
    },
    RectSelect,
    LassoSelect,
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
}

impl SelectionState {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.texts.is_empty()
    }

    pub fn clear(&mut self) {
        self.page = None;
        self.strokes.clear();
        self.texts.clear();
    }
}

/// Comandos/intenções enviados pela View para o `NotebookViewModel`.
#[derive(Debug, Clone, PartialEq)]
pub enum NotebookCommand {
    AdvanceAnimation { delta_progress: f32 },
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
    DeleteSelection,
    ClearSelection,
    Undo,
    Redo,
    SetGhostingEnabled(bool),
    SetGhostingOpacity(f32),
    SetPaperAge(f32),
    SetPaperNoise(f32),
    SetPaperPattern(PaperPattern),
    SetPageTurnAnimation(bool),
    StartClosing,
    AddFavoriteColor(ColorRgba),
    RemoveFavoriteColor(ColorRgba),
    Save,
}

#[derive(Debug, Clone, PartialEq)]
enum EditAction {
    AddStroke { page: PageNumber, stroke: Stroke },
    EraseStrokes { page: PageNumber, removed: Vec<Stroke> },
    AddTextBlock { page: PageNumber, block: TextBlock },
    UpdateTextBlock {
        page: PageNumber,
        id: TextBlockId,
        old_content: String,
        new_content: String,
    },
    DeleteMixed {
        page: PageNumber,
        strokes: Vec<Stroke>,
        texts: Vec<TextBlock>,
    },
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
        let intersects = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / ((yj - yi) + f32::EPSILON) + xi);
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
    last_created_text_id: Option<TextBlockId>,
    page_turn_animation_enabled: bool,
    undo_stack: Vec<EditAction>,
    redo_stack: Vec<EditAction>,
    next_stroke_id: u64,
    next_text_id: u64,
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
            last_created_text_id: None,
            page_turn_animation_enabled: true,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_stroke_id,
            next_text_id,
        }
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
                let (color, width) = match &self.active_tool {
                    ToolKind::Pen { color, width } => (*color, *width),
                    _ => (ColorRgba::rgb(28, 42, 68), 2.2),
                };
                let stroke = Stroke {
                    id: StrokeId(self.next_stroke_id),
                    color,
                    width,
                    points,
                };
                self.next_stroke_id += 1;
                self.apply_action(EditAction::AddStroke { page, stroke });
                self.notebook.mark_page_edited(page);
            }
            NotebookCommand::EraseAt { page, x, y } => {
                let radius = match &self.active_tool {
                    ToolKind::Eraser { radius } => *radius,
                    _ => 14.0,
                };
                let removed = self.remove_strokes_near(page, x, y, radius);
                if !removed.is_empty() {
                    self.undo_stack
                        .push(EditAction::EraseStrokes { page, removed });
                    self.redo_stack.clear();
                    self.notebook.mark_page_edited(page);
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
            }
            NotebookCommand::UpdateTextBox { page, id, content } => {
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
                    }
                }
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
                        let tx2 = t.x + t.width;
                        let ty2 = t.y + t.font_size * 1.6;
                        if t.x <= rx && tx2 >= lx && t.y <= by && ty2 >= ty {
                            texts.push(t.id);
                        }
                    }
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                };
            }
            NotebookCommand::SelectByLasso { page, polygon } => {
                let mut strokes = Vec::new();
                let mut texts = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    for s in &p.layers.strokes {
                        if s.points.iter().any(|pt| point_in_polygon(pt.x, pt.y, &polygon)) {
                            strokes.push(s.id);
                        }
                    }
                    for t in &p.layers.text_blocks {
                        let cx = t.x + t.width * 0.25;
                        let cy = t.y + t.font_size * 0.6;
                        if point_in_polygon(t.x, t.y, &polygon)
                            || point_in_polygon(cx, cy, &polygon)
                        {
                            texts.push(t.id);
                        }
                    }
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                };
            }
            NotebookCommand::SelectAllOnPage(page) => {
                let mut strokes = Vec::new();
                let mut texts = Vec::new();
                if let Some(p) = self.notebook.page(page) {
                    strokes = p.layers.strokes.iter().map(|s| s.id).collect();
                    texts = p.layers.text_blocks.iter().map(|t| t.id).collect();
                }
                self.selection = SelectionState {
                    page: Some(page),
                    strokes,
                    texts,
                };
            }
            NotebookCommand::DeleteSelection => {
                if let Some(page) = self.selection.page {
                    let sel_strokes = self.selection.strokes.clone();
                    let sel_texts = self.selection.texts.clone();
                    if !sel_strokes.is_empty() || !sel_texts.is_empty() {
                        let mut removed_strokes = Vec::new();
                        let mut removed_texts = Vec::new();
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
                        }
                        if !removed_strokes.is_empty() || !removed_texts.is_empty() {
                            self.undo_stack.push(EditAction::DeleteMixed {
                                page,
                                strokes: removed_strokes,
                                texts: removed_texts,
                            });
                            self.redo_stack.clear();
                            self.notebook.mark_page_edited(page);
                        }
                        self.selection.clear();
                    }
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
                }
            }
            NotebookCommand::Redo => {
                if let Some(action) = self.redo_stack.pop() {
                    self.apply_action_without_clearing_redo(action);
                    self.selection.clear();
                }
            }
            NotebookCommand::SetGhostingEnabled(enabled) => {
                self.notebook.ghosting.enabled = enabled;
            }
            NotebookCommand::SetGhostingOpacity(opacity) => {
                self.notebook.ghosting.opacity = opacity.clamp(0.0, 0.35);
            }
            NotebookCommand::SetPaperAge(age) => {
                self.notebook.paper_style.paper_age = age.clamp(0.0, 1.0);
            }
            NotebookCommand::SetPaperNoise(noise) => {
                self.notebook.paper_style.paper_noise = noise.clamp(0.0, 1.0);
            }
            NotebookCommand::SetPaperPattern(pattern) => {
                self.notebook.paper_style.pattern = pattern;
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
            EditAction::EraseStrokes { page, removed } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !removed.iter().any(|r| r.id == s.id));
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
            EditAction::DeleteMixed {
                page,
                strokes,
                texts,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers
                        .strokes
                        .retain(|s| !strokes.iter().any(|r| r.id == s.id));
                    p.layers
                        .text_blocks
                        .retain(|t| !texts.iter().any(|r| r.id == t.id));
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
            EditAction::EraseStrokes { page, removed } => {
                if let Some(p) = self.notebook.page_mut(*page) {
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
            EditAction::DeleteMixed {
                page,
                strokes,
                texts,
            } => {
                if let Some(p) = self.notebook.page_mut(*page) {
                    p.layers.strokes.extend(strokes.iter().cloned());
                    p.layers.text_blocks.extend(texts.iter().cloned());
                }
                action.clone()
            }
        }
    }

    fn remove_strokes_near(&mut self, page: PageNumber, x: f32, y: f32, radius: f32) -> Vec<Stroke> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_model::{CoverStyle, InMemoryNotebookStore, NotebookId};

    #[test]
    fn smooth_stroke_points_subdivides_curves_and_keeps_endpoints() {
        let pts = vec![
            StrokePoint { x: 0.0, y: 0.0, pressure: 1.0 },
            StrokePoint { x: 20.0, y: 30.0, pressure: 1.0 },
            StrokePoint { x: 50.0, y: 10.0, pressure: 1.0 },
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
            points: vec![StrokePoint { x: 20.0, y: 20.0, pressure: 1.0 }],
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
        assert!(vm.notebook().page(p1).unwrap().layers.text_blocks.is_empty());

        vm.dispatch(NotebookCommand::Undo).unwrap();
        assert_eq!(vm.notebook().page(p1).unwrap().layers.strokes.len(), 1);
        assert_eq!(vm.notebook().page(p1).unwrap().layers.text_blocks.len(), 1);
    }
}
