use std::collections::HashMap;

use core_model::{
    ColorRgba, ImageId, Page, PageNumber, PaperPattern, PaperStyle, Stroke, StrokePoint, TableId,
    TextBlock, TextBlockId, PAGE_LOGICAL_HEIGHT, PAGE_LOGICAL_WIDTH,
};
use core_vm::{
    BookAnimationState, EraserMode, GhostingResolver, NotebookCommand, NotebookViewModel,
    PageTurnDirection, ShapeKind, ToolKind, generate_shape_points, is_arrow_stroke,
    smooth_stroke_points,
};
use eframe::egui;

use crate::fonts::font_id_for;
use crate::i18n::Strings;
use crate::updater::open_url_in_browser;

pub fn to_egui_color(c: ColorRgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Estado transitório de arrasto para ferramentas de seleção na UI.
pub enum ActiveSelectionDrag {
    Rect {
        page: PageNumber,
        start: (f32, f32),
        current: (f32, f32),
    },
    Lasso {
        page: PageNumber,
        points: Vec<(f32, f32)>,
    },
}

/// Estado transitório de desenho de formas geométricas.
pub struct ActiveShapeDrag {
    pub page: PageNumber,
    pub kind: ShapeKind,
    pub filled: bool,
    pub start: (f32, f32),
    pub current: (f32, f32),
}

/// Estado transitório de desenho de tabela automática.
pub struct ActiveTableDrag {
    pub page: PageNumber,
    pub rows: usize,
    pub cols: usize,
    pub color: ColorRgba,
    pub stroke_width: f32,
    pub start: (f32, f32),
    pub current: (f32, f32),
}

/// Estado transitório de redimensionamento de divisória de tabela.
pub struct ActiveTableDividerDrag {
    pub page: PageNumber,
    pub id: TableId,
    pub is_col: bool,
    pub index: usize,
    pub last_pointer: f32,
}

/// Estado transitório de redimensionamento de imagem na página.
pub struct ActiveImageResize {
    pub page: PageNumber,
    pub id: ImageId,
    pub start_pointer: (f32, f32),
    pub orig_x: f32,
    pub orig_y: f32,
    pub orig_w: f32,
    pub orig_h: f32,
    pub current_w: f32,
    pub current_h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformHandle {
    Move,
    ScaleNW,
    ScaleNE,
    ScaleSW,
    ScaleSE,
    Rotate,
}

/// Estado transitório da operação Transformar (`Ctrl + T`).
#[derive(Debug, Clone)]
pub struct ActiveTransformState {
    pub page: PageNumber,
    pub center: (f32, f32),
    pub half_size: (f32, f32),
    pub dx: f32,
    pub dy: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub angle_rad: f32,
    pub dragging: Option<TransformHandle>,
    pub drag_start_pointer: (f32, f32),
    pub drag_orig_dx: f32,
    pub drag_orig_dy: f32,
    pub drag_orig_sx: f32,
    pub drag_orig_sy: f32,
    pub drag_orig_angle: f32,
}

impl ActiveTransformState {
    pub fn from_selection(vm: &NotebookViewModel, page: PageNumber) -> Option<Self> {
        let sel = vm.selection();
        if sel.page != Some(page)
            || (sel.strokes.is_empty()
                && sel.texts.is_empty()
                && sel.tables.is_empty()
                && sel.images.is_empty())
        {
            return None;
        }
        let p = vm.notebook().page(page)?;
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut found = false;
        for s in &p.layers.strokes {
            if sel.strokes.contains(&s.id) {
                for pt in &s.points {
                    min_x = min_x.min(pt.x);
                    min_y = min_y.min(pt.y);
                    max_x = max_x.max(pt.x);
                    max_y = max_y.max(pt.y);
                    found = true;
                }
            }
        }
        for t in &p.layers.text_blocks {
            if sel.texts.contains(&t.id) {
                min_x = min_x.min(t.x);
                min_y = min_y.min(t.y);
                max_x = max_x.max(t.x + t.width);
                max_y = max_y.max(t.y + t.height.unwrap_or(t.font_size * 1.6));
                found = true;
            }
        }
        for tbl in &p.layers.tables {
            if sel.tables.contains(&tbl.id) {
                min_x = min_x.min(tbl.x);
                min_y = min_y.min(tbl.y);
                max_x = max_x.max(tbl.x + tbl.total_width());
                max_y = max_y.max(tbl.y + tbl.total_height());
                found = true;
            }
        }
        for img in &p.layers.images {
            if sel.images.contains(&img.id) {
                min_x = min_x.min(img.x);
                min_y = min_y.min(img.y);
                max_x = max_x.max(img.x + img.width);
                max_y = max_y.max(img.y + img.height);
                found = true;
            }
        }
        if !found {
            return None;
        }
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let hw = ((max_x - min_x) * 0.5).max(16.0) + 6.0;
        let hh = ((max_y - min_y) * 0.5).max(16.0) + 6.0;
        Some(Self {
            page,
            center: (cx, cy),
            half_size: (hw, hh),
            dx: 0.0,
            dy: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            angle_rad: 0.0,
            dragging: None,
            drag_start_pointer: (0.0, 0.0),
            drag_orig_dx: 0.0,
            drag_orig_dy: 0.0,
            drag_orig_sx: 1.0,
            drag_orig_sy: 1.0,
            drag_orig_angle: 0.0,
        })
    }
}

/// Ações pedidas pelo menu de contexto (botão direito) numa página.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageContextAction {
    None,
    InsertImageFile(PageNumber),
    PasteImageClipboard(PageNumber),
    PasteSelection(PageNumber),
    StartTransform(PageNumber),
}

/// Divide texto em segmentos `(trecho, eh_url)` para destacar e abrir links externos.
pub fn split_text_with_urls(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < text.len() {
        let rest = &text[pos..];
        let next_http = rest.find("http://");
        let next_https = rest.find("https://");
        let next_www = rest.find("www.");
        let found = [next_http, next_https, next_www]
            .into_iter()
            .flatten()
            .min();
        match found {
            Some(rel) => {
                if rel > 0 {
                    out.push((&rest[..rel], false));
                }
                let url_start = &rest[rel..];
                let url_len = url_start
                    .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                    .unwrap_or(url_start.len());
                let url = &url_start[..url_len];
                if !url.is_empty() {
                    out.push((url, true));
                }
                pos += rel + url_len;
            }
            None => {
                out.push((rest, false));
                break;
            }
        }
    }
    out
}

pub fn normalize_external_url(url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("https://{url}")
    }
}

/// Estado transitório de arrasto da ferramenta Mover.
pub struct ActiveMoveDrag {
    pub page: PageNumber,
    pub start: (f32, f32),
    pub current: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransformKind {
    Move,
    ResizeWidth,
    ResizeHeight,
    ResizeBoth,
}

/// Estado transitório de mover/redimensionar uma caixa de texto selecionada.
pub struct ActiveTextTransform {
    pub page: PageNumber,
    pub id: TextBlockId,
    pub kind: TextTransformKind,
    pub start_pointer: (f32, f32),
    pub orig_x: f32,
    pub orig_y: f32,
    pub orig_width: f32,
    pub orig_height: f32,
    pub current_x: f32,
    pub current_y: f32,
    pub current_width: f32,
    pub current_height: f32,
}

/// Estado transitório de edição inline de um bloco de texto sobre a folha.
pub struct InlineTextEdit {
    pub page: PageNumber,
    pub id: TextBlockId,
    pub buffer: String,
    pub just_opened: bool,
}

/// Constrói um `LayoutJob` com formatação completa por linha (sublinhado, riscado, fonte, cor e links).
fn build_text_layout_job(
    text: &str,
    font_id: egui::FontId,
    color: egui::Color32,
    wrap_width: f32,
    underline: bool,
    strikethrough: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width.max(60.0);
    let link_color = egui::Color32::from_rgb(48, 118, 224);
    for (segment, is_url) in split_text_with_urls(text) {
        let seg_color = if is_url { link_color } else { color };
        let format = egui::TextFormat {
            font_id: font_id.clone(),
            color: seg_color,
            underline: if underline || is_url {
                egui::Stroke::new(1.2, seg_color)
            } else {
                egui::Stroke::NONE
            },
            strikethrough: if strikethrough {
                egui::Stroke::new(1.2, color)
            } else {
                egui::Stroke::NONE
            },
            ..Default::default()
        };
        job.append(segment, 0.0, format);
    }
    if text.is_empty() {
        job.append(
            "",
            0.0,
            egui::TextFormat {
                font_id,
                color,
                ..Default::default()
            },
        );
    }
    job
}

fn measure_text_block_rect(
    painter: &egui::Painter,
    block: &TextBlock,
    page_origin: egui::Pos2,
    sx: f32,
    sy: f32,
    scale: f32,
) -> egui::Rect {
    let font_id = font_id_for(block.font_family.as_deref(), block.font_size * scale);
    let col = to_egui_color(block.color);
    let wrap_w = block.width.max(80.0) * sx;
    let display = if block.content.is_empty() {
        " "
    } else {
        block.content.as_str()
    };
    let job = build_text_layout_job(
        display,
        font_id,
        col,
        wrap_w,
        block.underline,
        block.strikethrough,
    );
    let galley = painter.layout_job(job);
    let pos = egui::pos2(
        page_origin.x + block.x * sx,
        page_origin.y + block.y * sy,
    );
    let size = egui::vec2(
        galley.size().x.max((80.0 * scale).min(wrap_w)),
        galley
            .size()
            .y
            .max(block.height.unwrap_or(0.0) * sy)
            .max(block.font_size * 1.4 * scale),
    );
    egui::Rect::from_min_size(pos, size)
}

/// Desenha a capa traseira e o stack de folhas por trás do livro aberto (igual a um caderno físico).
pub fn draw_book_backdrop_and_stack(
    painter: &egui::Painter,
    spread_rect: egui::Rect,
    cover_color: ColorRgba,
    paper: &PaperStyle,
    dark_mode: bool,
) {
    let base = to_egui_color(paper.effective_base_color_for_theme(dark_mode));
    let edge_border = if dark_mode {
        egui::Color32::from_rgb(76, 72, 68)
    } else {
        egui::Color32::from_rgb(168, 156, 138)
    };

    let drop_shadow = spread_rect
        .expand2(egui::vec2(14.0, 12.0))
        .translate(egui::vec2(0.0, 6.0));
    painter.rect_filled(drop_shadow, 14.0, egui::Color32::from_black_alpha(75));

    let cover_rect = spread_rect.expand2(egui::vec2(8.0, 6.0));
    painter.rect_filled(cover_rect, 12.0, to_egui_color(cover_color));
    painter.rect_stroke(
        cover_rect,
        12.0,
        egui::Stroke::new(1.5, egui::Color32::from_rgb(24, 20, 18)),
        egui::StrokeKind::Inside,
    );

    for layer in (1..=4).rev() {
        let offset = layer as f32 * 1.8;
        let stack_rect = egui::Rect::from_min_max(
            egui::pos2(spread_rect.left() - offset, spread_rect.top() + offset * 0.35),
            egui::pos2(spread_rect.right() + offset, spread_rect.bottom() + offset),
        );
        let shade = (242 - layer * 6).clamp(180, 250) as u8;
        let stack_fill = egui::Color32::from_rgb(
            ((base.r() as u16 + shade as u16) / 2) as u8,
            ((base.g() as u16 + shade as u16) / 2) as u8,
            ((base.b() as u16 + shade as u16) / 2) as u8,
        );
        painter.rect_filled(stack_rect, 10.0, stack_fill);
        painter.rect_stroke(
            stack_rect,
            10.0,
            egui::Stroke::new(0.8, edge_border),
            egui::StrokeKind::Inside,
        );
    }
}

/// Desenha a dobra central realista entre a página esquerda e a página direita.
pub fn draw_center_fold_shadow(painter: &egui::Painter, spread_rect: egui::Rect) {
    let cx = spread_rect.center().x;
    let bands = [(20.0, 14), (12.0, 24), (6.0, 38), (2.0, 65)];
    for (half_w, alpha) in bands {
        let r = egui::Rect::from_min_max(
            egui::pos2(cx - half_w, spread_rect.top()),
            egui::pos2(cx + half_w, spread_rect.bottom()),
        );
        painter.rect_filled(r, 0.0, egui::Color32::from_black_alpha(alpha));
    }
    painter.line_segment(
        [
            egui::pos2(cx, spread_rect.top()),
            egui::pos2(cx, spread_rect.bottom()),
        ],
        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(90)),
    );
}

/// Desenha a animação 2.5D de viragem de página quando `TurningPage` está ativo.
pub fn draw_page_turn_overlay(
    painter: &egui::Painter,
    spread_rect: egui::Rect,
    paper: &PaperStyle,
    animation: BookAnimationState,
    dark_mode: bool,
) {
    let BookAnimationState::TurningPage {
        direction,
        progress,
    } = animation
    else {
        return;
    };

    let p = progress.clamp(0.0, 1.0);
    let cx = spread_rect.center().x;
    let half_w = spread_rect.width() * 0.5;
    let angle = p * std::f32::consts::PI;
    let cos_a = angle.cos();
    let sin_a = angle.sin();

    let span = half_w * cos_a.abs().max(0.04);
    let going_left = match direction {
        PageTurnDirection::Forward => cos_a >= 0.0,
        PageTurnDirection::Backward => cos_a < 0.0,
    };

    let leaf_rect = if going_left {
        egui::Rect::from_min_max(
            egui::pos2(cx, spread_rect.top()),
            egui::pos2(cx + span, spread_rect.bottom()),
        )
    } else {
        egui::Rect::from_min_max(
            egui::pos2(cx - span, spread_rect.top()),
            egui::pos2(cx, spread_rect.bottom()),
        )
    };

    let shadow_alpha = (sin_a * 65.0).round() as u8;
    painter.rect_filled(
        leaf_rect.expand2(egui::vec2(8.0 * sin_a, 0.0)),
        4.0,
        egui::Color32::from_black_alpha(shadow_alpha),
    );

    let base = to_egui_color(paper.effective_base_color_for_theme(dark_mode));
    let shade = (1.0 - 0.12 * sin_a).clamp(0.8, 1.0);
    let leaf_col = egui::Color32::from_rgb(
        (base.r() as f32 * shade) as u8,
        (base.g() as f32 * shade) as u8,
        (base.b() as f32 * shade) as u8,
    );
    painter.rect_filled(leaf_rect, 4.0, leaf_col);
    painter.rect_stroke(
        leaf_rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(185, 174, 154)),
        egui::StrokeKind::Inside,
    );
}

fn draw_paper_pattern(
    painter: &egui::Painter,
    rect: egui::Rect,
    paper: &PaperStyle,
    dark_mode: bool,
    sx: f32,
    sy: f32,
) {
    let s = ((sx + sy) * 0.5).max(0.001);
    let map = |x: f32, y: f32| egui::pos2(rect.left() + x * sx, rect.top() + y * sy);
    let w = PAGE_LOGICAL_WIDTH;
    let h = PAGE_LOGICAL_HEIGHT;
    let line_col = to_egui_color(paper.effective_line_color_for_theme(dark_mode));
    let spacing = paper.line_spacing.max(12.0);
    let pad_x = 14.0;
    let pad_top = spacing + 8.0;

    match paper.pattern {
        PaperPattern::Ruled => {
            let mut y = pad_top;
            while y < h - 20.0 {
                painter.line_segment(
                    [map(pad_x, y), map(w - pad_x, y)],
                    egui::Stroke::new(0.9 * s, line_col),
                );
                y += spacing;
            }
        }
        PaperPattern::Grid => {
            let mut y = pad_top;
            while y < h - 16.0 {
                painter.line_segment(
                    [map(pad_x, y), map(w - pad_x, y)],
                    egui::Stroke::new(0.75 * s, line_col),
                );
                y += spacing;
            }
            let mut x = pad_x;
            while x < w - pad_x {
                painter.line_segment(
                    [map(x, pad_top), map(x, h - 18.0)],
                    egui::Stroke::new(0.75 * s, line_col),
                );
                x += spacing;
            }
        }
        PaperPattern::DotGrid => {
            let mut y = pad_top;
            while y < h - 18.0 {
                let mut x = pad_x + 4.0;
                while x < w - pad_x {
                    painter.circle_filled(map(x, y), (1.1 * s).max(0.4), line_col);
                    x += spacing;
                }
                y += spacing;
            }
        }
        PaperPattern::MusicStaff => {
            let line_gap = (spacing * 0.28).clamp(5.0, 10.0);
            let staff_gap = (spacing * 1.45).max(26.0);
            let mut y = pad_top + 6.0;
            while y + line_gap * 4.0 < h - 24.0 {
                for i in 0..5 {
                    let ly = y + i as f32 * line_gap;
                    painter.line_segment(
                        [map(pad_x, ly), map(w - pad_x, ly)],
                        egui::Stroke::new(0.85 * s, line_col),
                    );
                }
                y += line_gap * 4.0 + staff_gap;
            }
        }
        PaperPattern::Isometric => {
            let step = spacing.max(16.0);
            let dx = step * 0.8660254;
            let dy = step * 0.5;
            let top = pad_top;
            let bottom = h - 18.0;
            let left = pad_x;
            let right = w - pad_x;

            let mut x = left;
            while x <= right {
                painter.line_segment(
                    [map(x, top), map(x, bottom)],
                    egui::Stroke::new(0.6 * s, line_col),
                );
                x += dx;
            }

            let span_h = bottom - top;
            let slope = dy / dx;
            let mut y0 = top - (right - left) * slope;
            while y0 <= bottom + (right - left) * slope {
                let p1 = map(left, y0);
                let p2 = map(right, y0 + (right - left) * slope);
                if p1.y.max(p2.y) >= rect.top() + top * sy
                    && p1.y.min(p2.y) <= rect.top() + bottom * sy
                {
                    painter.line_segment([p1, p2], egui::Stroke::new(0.55 * s, line_col));
                }
                let q1 = map(left, y0);
                let q2 = map(right, y0 - (right - left) * slope);
                if q1.y.max(q2.y) >= rect.top() + top * sy
                    && q1.y.min(q2.y) <= rect.top() + bottom * sy
                    && span_h > 0.0
                {
                    painter.line_segment([q1, q2], egui::Stroke::new(0.55 * s, line_col));
                }
                y0 += step;
            }
        }
        PaperPattern::Cornell => {
            let header_y = 52.0;
            let summary_y = (h - 90.0).max(header_y + 60.0);
            let cue_x = (w * 0.28).clamp(80.0, 150.0);
            let accent = paper
                .margin_color
                .map(to_egui_color)
                .unwrap_or(egui::Color32::from_rgba_unmultiplied(186, 92, 92, 165));

            painter.line_segment(
                [map(pad_x, header_y), map(w - pad_x, header_y)],
                egui::Stroke::new(1.2 * s, accent),
            );
            painter.line_segment(
                [map(pad_x, summary_y), map(w - pad_x, summary_y)],
                egui::Stroke::new(1.2 * s, accent),
            );
            painter.line_segment(
                [map(cue_x, header_y), map(cue_x, summary_y)],
                egui::Stroke::new(1.2 * s, accent),
            );

            let mut y = header_y + spacing;
            while y < summary_y - 6.0 {
                painter.line_segment(
                    [map(cue_x + 8.0, y), map(w - pad_x, y)],
                    egui::Stroke::new(0.8 * s, line_col),
                );
                y += spacing;
            }
        }
        PaperPattern::Blank => {}
    }

    if paper.pattern != PaperPattern::Cornell {
        if let Some(margin) = paper.margin_color {
            let mx = 42.0;
            painter.line_segment(
                [map(mx, 0.0), map(mx, h)],
                egui::Stroke::new(1.1 * s, to_egui_color(margin)),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_single_stroke(
    painter: &egui::Painter,
    stroke: &Stroke,
    rect: egui::Rect,
    dx: f32,
    dy: f32,
    transform: Option<&ActiveTransformState>,
    is_selected: bool,
    sx: f32,
    sy: f32,
    scale: f32,
) {
    let tx_pt = |px: f32, py: f32| -> (f32, f32) {
        if let Some(tr) = transform.filter(|_| is_selected) {
            let rx = (px - tr.center.0) * tr.scale_x;
            let ry = (py - tr.center.1) * tr.scale_y;
            let cos_a = tr.angle_rad.cos();
            let sin_a = tr.angle_rad.sin();
            (
                tr.center.0 + rx * cos_a - ry * sin_a + tr.dx,
                tr.center.1 + rx * sin_a + ry * cos_a + tr.dy,
            )
        } else {
            (px + dx, py + dy)
        }
    };
    let to_screen =
        |p: (f32, f32)| egui::pos2(rect.left() + p.0 * sx, rect.top() + p.1 * sy);

    let color = if stroke.is_highlighter {
        egui::Color32::from_rgba_unmultiplied(
            stroke.color.r,
            stroke.color.g,
            stroke.color.b,
            stroke.color.a.min(110),
        )
    } else {
        to_egui_color(stroke.color)
    };

    // Seta simétrica: desenha haste e duas abas separadas a partir da ponta,
    // evitando a assimetria causada pelo miter/join duplicado numa polilinha única.
    if is_arrow_stroke(stroke) {
        let p0 = tx_pt(stroke.points[0].x, stroke.points[0].y);
        let p1 = tx_pt(stroke.points[1].x, stroke.points[1].y);
        let p2 = tx_pt(stroke.points[2].x, stroke.points[2].y);
        let p4 = tx_pt(stroke.points[4].x, stroke.points[4].y);
        let s0 = to_screen(p0);
        let tip = to_screen(p1);
        let w1 = to_screen(p2);
        let w2 = to_screen(p4);
        let st = egui::Stroke::new((stroke.width * scale).max(0.8), color);
        painter.line_segment([s0, tip], st);
        painter.line_segment([tip, w1], st);
        painter.line_segment([tip, w2], st);
        painter.circle_filled(tip, (stroke.width * scale * 0.5).max(0.8), color);
        return;
    }

    let pts: Vec<egui::Pos2> = if stroke.smooth {
        smooth_stroke_points(&stroke.points, 5)
    } else {
        stroke.points.iter().map(|p| (p.x, p.y)).collect()
    }
    .into_iter()
    .map(|(px, py)| to_screen(tx_pt(px, py)))
    .collect();

    if stroke.filled && pts.len() >= 3 {
        let mut poly = pts.clone();
        if poly.first() == poly.last() {
            poly.pop();
        }
        if poly.len() >= 3 {
            painter.add(egui::Shape::convex_polygon(
                poly,
                color,
                egui::Stroke::new((stroke.width * scale).max(1.0), color),
            ));
        }
    } else if pts.len() == 1 {
        painter.circle_filled(pts[0], (stroke.width * scale * 0.5).max(1.0), color);
    } else if pts.len() >= 2 {
        painter.add(egui::Shape::line(
            pts.clone(),
            egui::Stroke::new((stroke.width * scale).max(0.6), color),
        ));
    }

    if is_selected && transform.is_none() && !pts.is_empty() {
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for p in &pts {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let bb = egui::Rect::from_min_max(
            egui::pos2(min_x - 4.0, min_y - 4.0),
            egui::pos2(max_x + 4.0, max_y + 4.0),
        );
        painter.rect_stroke(
            bb,
            3.0,
            egui::Stroke::new(1.2, egui::Color32::from_rgb(56, 132, 244)),
            egui::StrokeKind::Outside,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_page_in_rect(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    active_stroke: &mut Option<(PageNumber, Vec<StrokePoint>)>,
    active_shape: &mut Option<ActiveShapeDrag>,
    active_table: &mut Option<ActiveTableDrag>,
    active_table_divider: &mut Option<ActiveTableDividerDrag>,
    active_image_resize: &mut Option<ActiveImageResize>,
    active_transform: &mut Option<ActiveTransformState>,
    active_sel_drag: &mut Option<ActiveSelectionDrag>,
    active_move_drag: &mut Option<ActiveMoveDrag>,
    active_text_transform: &mut Option<ActiveTextTransform>,
    inline_edit: &mut Option<InlineTextEdit>,
    last_focused_page: &mut Option<PageNumber>,
    paper_texture: Option<&egui::TextureHandle>,
    image_textures: &mut HashMap<ImageId, egui::TextureHandle>,
    page: Page,
    paper: &PaperStyle,
    rect: egui::Rect,
    is_left: bool,
    single_page: bool,
    dark_mode: bool,
    strings: Strings,
) -> PageContextAction {
    let mut ctx_action = PageContextAction::None;
    let response = ui.interact(
        rect,
        ui.id().with(("page", page.number.get())),
        egui::Sense::click_and_drag(),
    );
    let painter = ui.painter_at(rect);

    // Coordenadas lógicas fixas da página -> pixéis no ecrã (escala uniforme para caber na janela).
    let sx = (rect.width() / PAGE_LOGICAL_WIDTH).max(0.001);
    let sy = (rect.height() / PAGE_LOGICAL_HEIGHT).max(0.001);
    let scale = ((sx + sy) * 0.5).max(0.001);
    let local_to_screen = |lx: f32, ly: f32| {
        egui::pos2(rect.left() + lx * sx, rect.top() + ly * sy)
    };
    let screen_to_local = |p: egui::Pos2| ((p.x - rect.left()) / sx, (p.y - rect.top()) / sy);

    let rounding = if single_page {
        egui::CornerRadius::same(10)
    } else if is_left {
        egui::CornerRadius {
            nw: 10,
            sw: 10,
            ne: 0,
            se: 0,
        }
    } else {
        egui::CornerRadius {
            nw: 0,
            ne: 10,
            se: 10,
            sw: 0,
        }
    };

    // 1. Fundo/textura procedural de fibras + pauta
    painter.rect_filled(
        rect,
        rounding,
        to_egui_color(paper.effective_base_color_for_theme(dark_mode)),
    );
    if let Some(tex) = paper_texture {
        let uv = egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(
                (PAGE_LOGICAL_WIDTH / 256.0).max(1.0),
                (PAGE_LOGICAL_HEIGHT / 256.0).max(1.0),
            ),
        );
        painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
    }
    draw_paper_pattern(&painter, rect, paper, dark_mode, sx, sy);

    // 2. Camada ghosting sutil (verso da folha espelhado)
    if let Some(ghost) = GhostingResolver::resolve(vm.notebook(), page.number) {
        let alpha = (ghost.opacity * 255.0).round() as u8;
        for stroke in &ghost.source_page.layers.strokes {
            let pts: Vec<egui::Pos2> = if stroke.smooth {
                smooth_stroke_points(&stroke.points, 4)
            } else {
                stroke.points.iter().map(|p| (p.x, p.y)).collect()
            }
            .into_iter()
            .map(|(px, py)| {
                let gx = if ghost.mirror_horizontal {
                    PAGE_LOGICAL_WIDTH - px
                } else {
                    px
                };
                local_to_screen(gx, py)
            })
            .collect();
            if pts.len() == 1 {
                painter.circle_filled(
                    pts[0],
                    (stroke.width * scale * 0.5).max(0.8),
                    egui::Color32::from_rgba_unmultiplied(
                        stroke.color.r,
                        stroke.color.g,
                        stroke.color.b,
                        alpha,
                    ),
                );
            } else if pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    pts,
                    egui::Stroke::new(
                        (stroke.width * scale).max(0.5),
                        egui::Color32::from_rgba_unmultiplied(
                            stroke.color.r,
                            stroke.color.g,
                            stroke.color.b,
                            alpha,
                        ),
                    ),
                ));
            }
        }
    }

    let sel = vm.selection().clone();
    let is_sel_page = sel.page == Some(page.number);
    // Delta em coordenadas lógicas da página (independente do tamanho da janela).
    let move_delta = active_move_drag
        .as_ref()
        .filter(|m| m.page == page.number)
        .map(|m| (m.current.0 - m.start.0, m.current.1 - m.start.1))
        .unwrap_or((0.0, 0.0));
    let transform_for_page = active_transform.as_ref().filter(|t| t.page == page.number);

    // 2b. Camada de imagens incorporadas (com suporte a rotação, escala, mover e remover)
    let mut image_resize_handles: Vec<(ImageId, egui::Rect, (f32, f32, f32, f32, f32))> =
        Vec::new();
    let mut image_delete_buttons: Vec<(ImageId, egui::Rect)> = Vec::new();
    let mut image_hit_rects: Vec<(ImageId, egui::Rect)> = Vec::new();
    for img in &page.layers.images {
        let tex = image_textures.entry(img.id).or_insert_with(|| {
            let decoded = image::load_from_memory(&img.png_bytes)
                .map(|d| d.to_rgba8())
                .unwrap_or_else(|_| image::RgbaImage::new(2, 2));
            let size = [decoded.width() as usize, decoded.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
            ui.ctx()
                .load_texture(format!("page_img_{}", img.id.0), ci, egui::TextureOptions::LINEAR)
        });
        let is_selected = is_sel_page && sel.images.contains(&img.id);
        let (dx, dy) = if is_selected { move_delta } else { (0.0, 0.0) };
        let (w, h) = active_image_resize
            .as_ref()
            .filter(|r| r.page == page.number && r.id == img.id)
            .map(|r| (r.current_w, r.current_h))
            .unwrap_or((img.width, img.height));
        let (cx_local, cy_local, draw_w, draw_h, draw_rot) =
            if let Some(tr) = transform_for_page.filter(|_| is_selected) {
                let icx = img.x + w * 0.5;
                let icy = img.y + h * 0.5;
                let rx = (icx - tr.center.0) * tr.scale_x;
                let ry = (icy - tr.center.1) * tr.scale_y;
                let ca = tr.angle_rad.cos();
                let sa = tr.angle_rad.sin();
                (
                    tr.center.0 + rx * ca - ry * sa + tr.dx,
                    tr.center.1 + rx * sa + ry * ca + tr.dy,
                    (w * tr.scale_x.abs()).max(24.0),
                    (h * tr.scale_y.abs()).max(24.0),
                    img.rotation_rad + tr.angle_rad,
                )
            } else {
                (
                    img.x + dx + w * 0.5,
                    img.y + dy + h * 0.5,
                    w,
                    h,
                    img.rotation_rad,
                )
            };
        let center_screen = local_to_screen(cx_local, cy_local);
        let hw = draw_w * 0.5 * sx;
        let hh = draw_h * 0.5 * sy;
        let ca = draw_rot.cos();
        let sa = draw_rot.sin();
        let rot_pt = |lx: f32, ly: f32| {
            egui::pos2(
                center_screen.x + lx * ca - ly * sa,
                center_screen.y + lx * sa + ly * ca,
            )
        };
        let p_nw = rot_pt(-hw, -hh);
        let p_ne = rot_pt(hw, -hh);
        let p_se = rot_pt(hw, hh);
        let p_sw = rot_pt(-hw, hh);

        let mut mesh = egui::Mesh::with_texture(tex.id());
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_nw,
            uv: egui::pos2(0.0, 0.0),
            color: egui::Color32::WHITE,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_ne,
            uv: egui::pos2(1.0, 0.0),
            color: egui::Color32::WHITE,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_se,
            uv: egui::pos2(1.0, 1.0),
            color: egui::Color32::WHITE,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_sw,
            uv: egui::pos2(0.0, 1.0),
            color: egui::Color32::WHITE,
        });
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));

        let img_rect = egui::Rect::from_center_size(
            center_screen,
            egui::vec2(draw_w * sx, draw_h * sy),
        );
        image_hit_rects.push((img.id, img_rect));

        if is_selected && transform_for_page.is_none() {
            let blue = egui::Color32::from_rgb(56, 132, 244);
            painter.add(egui::Shape::closed_line(
                vec![p_nw, p_ne, p_se, p_sw],
                egui::Stroke::new(1.5, blue),
            ));
            let corner = egui::Rect::from_center_size(p_se, egui::vec2(11.0, 11.0));
            painter.rect_filled(corner, 2.0, egui::Color32::from_rgb(38, 104, 214));
            image_resize_handles.push((
                img.id,
                corner.expand(5.0),
                (img.x, img.y, w, h, img.rotation_rad),
            ));

            // Botão rápido de remover imagem (×) no canto superior direito
            let del_rect = egui::Rect::from_center_size(p_ne, egui::vec2(18.0, 18.0));
            painter.circle_filled(del_rect.center(), 9.0, egui::Color32::from_rgb(205, 58, 58));
            painter.text(
                del_rect.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                egui::FontId::proportional(13.0),
                egui::Color32::WHITE,
            );
            image_delete_buttons.push((img.id, del_rect.expand(4.0)));
        }
    }

    // 3a. Camada de marcadores (highlight) — sempre POR TRÁS da tinta da caneta!
    for stroke in page.layers.strokes.iter().filter(|s| s.is_highlighter) {
        let is_selected = is_sel_page && sel.strokes.contains(&stroke.id);
        let (dx, dy) = if is_selected { move_delta } else { (0.0, 0.0) };
        draw_single_stroke(
            &painter,
            stroke,
            rect,
            dx,
            dy,
            transform_for_page,
            is_selected,
            sx,
            sy,
            scale,
        );
    }

    // 3b. Camada de tabelas
    let mut table_dividers: Vec<(TableId, bool, usize, egui::Rect)> = Vec::new();
    for tbl in &page.layers.tables {
        let is_selected = is_sel_page && sel.tables.contains(&tbl.id);
        let (dx, dy) = if is_selected { move_delta } else { (0.0, 0.0) };
        let transform = transform_for_page.filter(|_| is_selected);
        let (base_x, base_y, scale_w, scale_h) = if let Some(tr) = transform {
            let old_w = tbl.total_width();
            let old_h = tbl.total_height();
            let (px, py) = (tbl.x + old_w * 0.5, tbl.y + old_h * 0.5);
            let rx = (px - tr.center.0) * tr.scale_x;
            let ry = (py - tr.center.1) * tr.scale_y;
            let ca = tr.angle_rad.cos();
            let sa = tr.angle_rad.sin();
            let ncx = tr.center.0 + rx * ca - ry * sa + tr.dx;
            let ncy = tr.center.1 + rx * sa + ry * ca + tr.dy;
            let sw = tr.scale_x.abs();
            let sh = tr.scale_y.abs();
            let new_w = old_w * sw;
            let new_h = old_h * sh;
            (ncx - new_w * 0.5, ncy - new_h * 0.5, sw, sh)
        } else {
            (tbl.x + dx, tbl.y + dy, 1.0, 1.0)
        };
        let top_left = local_to_screen(base_x, base_y);
        let tx = top_left.x;
        let ty = top_left.y;
        let total_w = tbl.total_width() * scale_w * sx;
        let total_h = tbl.total_height() * scale_h * sy;
        let st = egui::Stroke::new(
            (tbl.stroke_width * scale).max(0.6),
            to_egui_color(tbl.color),
        );
        let outer = egui::Rect::from_min_size(egui::pos2(tx, ty), egui::vec2(total_w, total_h));
        painter.rect_stroke(outer, 0.0, st, egui::StrokeKind::Middle);

        let mut cx = tx;
        for (i, &cw) in tbl.col_widths.iter().enumerate() {
            cx += cw * scale_w * sx;
            painter.line_segment([egui::pos2(cx, ty), egui::pos2(cx, ty + total_h)], st);
            let hit = egui::Rect::from_min_max(
                egui::pos2(cx - 5.0, ty),
                egui::pos2(cx + 5.0, ty + total_h),
            );
            table_dividers.push((tbl.id, true, i, hit));
        }
        let mut ry = ty;
        for (i, &rh) in tbl.row_heights.iter().enumerate() {
            ry += rh * scale_h * sy;
            painter.line_segment([egui::pos2(tx, ry), egui::pos2(tx + total_w, ry)], st);
            let hit = egui::Rect::from_min_max(
                egui::pos2(tx, ry - 5.0),
                egui::pos2(tx + total_w, ry + 5.0),
            );
            table_dividers.push((tbl.id, false, i, hit));
        }
        if is_selected && transform.is_none() {
            painter.rect_stroke(
                outer.expand(3.0),
                2.0,
                egui::Stroke::new(1.2, egui::Color32::from_rgb(56, 132, 244)),
                egui::StrokeKind::Outside,
            );
        }
    }

    // 3c. Camada de traços de caneta e formas (por cima dos marcadores!)
    for stroke in page.layers.strokes.iter().filter(|s| !s.is_highlighter) {
        let is_selected = is_sel_page && sel.strokes.contains(&stroke.id);
        let (dx, dy) = if is_selected { move_delta } else { (0.0, 0.0) };
        draw_single_stroke(
            &painter,
            stroke,
            rect,
            dx,
            dy,
            transform_for_page,
            is_selected,
            sx,
            sy,
            scale,
        );
    }

    // 4. Camada blocos de texto (com LayoutJob por linha e edição inline isolada em Area)
    struct TextHandleEntry {
        id: TextBlockId,
        move_h: egui::Rect,
        right_h: egui::Rect,
        bottom_h: egui::Rect,
        corner_h: egui::Rect,
        rendered_height: f32,
        block: TextBlock,
    }
    let mut text_resize_handles: Vec<TextHandleEntry> = Vec::new();
    let pointer_pos_now = ui.input(|i| i.pointer.latest_pos());

    let push_handles = |painter: &egui::Painter,
                        handles: &mut Vec<TextHandleEntry>,
                        bb: egui::Rect,
                        rendered_height: f32,
                        block: &TextBlock| {
        painter.rect_stroke(
            bb,
            3.0,
            egui::Stroke::new(1.3, egui::Color32::from_rgb(56, 132, 244)),
            egui::StrokeKind::Outside,
        );
        let move_handle = egui::Rect::from_min_size(
            egui::pos2(bb.left(), bb.top() - 9.0),
            egui::vec2(28.0, 9.0),
        );
        painter.rect_filled(move_handle, 2.0, egui::Color32::from_rgb(56, 132, 244));

        let right_handle = egui::Rect::from_center_size(
            egui::pos2(bb.right(), bb.center().y),
            egui::vec2(9.0, 16.0),
        );
        painter.rect_filled(right_handle, 2.0, egui::Color32::from_rgb(56, 132, 244));

        let bottom_handle = egui::Rect::from_center_size(
            egui::pos2(bb.center().x, bb.bottom()),
            egui::vec2(16.0, 9.0),
        );
        painter.rect_filled(bottom_handle, 2.0, egui::Color32::from_rgb(56, 132, 244));

        let corner_handle = egui::Rect::from_center_size(
            egui::pos2(bb.right(), bb.bottom()),
            egui::vec2(10.0, 10.0),
        );
        painter.rect_filled(corner_handle, 2.0, egui::Color32::from_rgb(38, 104, 214));

        handles.push(TextHandleEntry {
            id: block.id,
            move_h: move_handle.expand(4.0),
            right_h: right_handle.expand(4.0),
            bottom_h: bottom_handle.expand(4.0),
            corner_h: corner_handle.expand(4.0),
            rendered_height,
            block: block.clone(),
        });
    };

    for block in &page.layers.text_blocks {
        let is_editing_this = inline_edit
            .as_ref()
            .is_some_and(|e| e.page == page.number && e.id == block.id);

        if is_editing_this {
            if let Some(edit) = inline_edit.as_mut() {
                let mut cur_x = block.x;
                let mut cur_y = block.y;
                let mut cur_w = block.width;
                let mut cur_h = block.height.unwrap_or(block.font_size * 2.2);
                if let Some(tr) = active_text_transform
                    .as_ref()
                    .filter(|t| t.page == page.number && t.id == block.id)
                {
                    cur_x = tr.current_x;
                    cur_y = tr.current_y;
                    cur_w = tr.current_width;
                    cur_h = tr.current_height;
                }

                let edit_pos = local_to_screen(cur_x, cur_y);
                let wrap_w = cur_w.max(120.0) * sx;
                let min_h = cur_h.max(block.font_size * 1.6) * scale;
                let font_id =
                    font_id_for(block.font_family.as_deref(), block.font_size * scale);
                let col = to_egui_color(block.color);
                let underline = block.underline;
                let strikethrough = block.strikethrough;
                let bold = block.bold;

                let mut committed = false;
                let mut area_rect = egui::Rect::from_min_size(edit_pos, egui::vec2(wrap_w, min_h));
                // Usar Area isolada garante que o TextEdit nunca afeta o layout dos botões ◀ / ▶!
                egui::Area::new(ui.id().with(("inline_text_area", page.number.get(), block.id.0)))
                    .fixed_pos(edit_pos)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        let mut layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
                            let job = build_text_layout_job(
                                text,
                                font_id.clone(),
                                col,
                                wrap_width.max(wrap_w),
                                underline,
                                strikethrough,
                            );
                            ui.fonts(|f| f.layout_job(job))
                        };
                        let inner = egui::Frame::NONE
                            .fill(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                            .inner_margin(egui::Margin::same(3))
                            .show(ui, |ui| {
                                let te = egui::TextEdit::multiline(&mut edit.buffer)
                                    .font(font_id.clone())
                                    .text_color(col)
                                    .frame(false)
                                    .desired_width(wrap_w)
                                    .min_size(egui::vec2(wrap_w, min_h))
                                    .layouter(&mut layouter);
                                let resp = ui.add(te);
                                if bold {
                                    ui.painter().rect_stroke(
                                        resp.rect.expand(1.0),
                                        2.0,
                                        egui::Stroke::new(0.8, col.linear_multiply(0.35)),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                if edit.just_opened {
                                    resp.request_focus();
                                    edit.just_opened = false;
                                }
                                let is_dragging_handle = active_text_transform
                                    .as_ref()
                                    .is_some_and(|t| t.page == page.number && t.id == block.id);
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    committed = true;
                                } else if resp.lost_focus() && !is_dragging_handle {
                                    // Não fecha se o utilizador clicou numa das alças de mover/redimensionar
                                    let on_handle = pointer_pos_now.is_some_and(|p| {
                                        let bb = resp.rect.expand(6.0);
                                        let move_h = egui::Rect::from_min_size(
                                            egui::pos2(bb.left(), bb.top() - 12.0),
                                            egui::vec2(36.0, 16.0),
                                        );
                                        let right_h = egui::Rect::from_center_size(
                                            egui::pos2(bb.right(), bb.center().y),
                                            egui::vec2(18.0, 24.0),
                                        );
                                        let bottom_h = egui::Rect::from_center_size(
                                            egui::pos2(bb.center().x, bb.bottom()),
                                            egui::vec2(24.0, 18.0),
                                        );
                                        let corner_h = egui::Rect::from_center_size(
                                            egui::pos2(bb.right(), bb.bottom()),
                                            egui::vec2(18.0, 18.0),
                                        );
                                        move_h.contains(p)
                                            || right_h.contains(p)
                                            || bottom_h.contains(p)
                                            || corner_h.contains(p)
                                    });
                                    if !on_handle {
                                        committed = true;
                                    }
                                }
                            });
                        area_rect = inner.response.rect;
                    });

                push_handles(
                    &painter,
                    &mut text_resize_handles,
                    area_rect.expand(2.0),
                    area_rect.height() / scale,
                    block,
                );

                if committed {
                    if edit.buffer.trim().is_empty() {
                        let _ = vm.dispatch(NotebookCommand::DeleteTextBox {
                            page: edit.page,
                            id: edit.id,
                        });
                    } else {
                        let _ = vm.dispatch(NotebookCommand::UpdateTextBox {
                            page: edit.page,
                            id: edit.id,
                            content: edit.buffer.clone(),
                        });
                    }
                    *inline_edit = None;
                }
            }
        } else {
            let is_selected = is_sel_page && sel.texts.contains(&block.id);
            let transform = transform_for_page.filter(|_| is_selected);
            let mut render_block = block.clone();
            if let Some(tr) = active_text_transform
                .as_ref()
                .filter(|t| t.page == page.number && t.id == block.id)
            {
                render_block.x = tr.current_x;
                render_block.y = tr.current_y;
                render_block.width = tr.current_width;
                render_block.height = Some(tr.current_height);
            } else if let Some(tr) = transform {
                let rx = (block.x - tr.center.0) * tr.scale_x;
                let ry = (block.y - tr.center.1) * tr.scale_y;
                let ca = tr.angle_rad.cos();
                let sa = tr.angle_rad.sin();
                render_block.x = tr.center.0 + rx * ca - ry * sa + tr.dx;
                render_block.y = tr.center.1 + rx * sa + ry * ca + tr.dy;
                render_block.width *= tr.scale_x.abs();
                if let Some(h) = block.height {
                    render_block.height = Some(h * tr.scale_y.abs());
                }
            } else if is_selected {
                render_block.x += move_delta.0;
                render_block.y += move_delta.1;
            }

            let font_id = font_id_for(
                render_block.font_family.as_deref(),
                render_block.font_size * scale,
            );
            let col = to_egui_color(render_block.color);
            let pos = local_to_screen(render_block.x, render_block.y);
            let wrap_w = render_block.width.max(80.0) * sx;

            if render_block.bold {
                let bold_job = build_text_layout_job(
                    &render_block.content,
                    font_id.clone(),
                    col,
                    wrap_w,
                    false,
                    false,
                );
                let bold_galley = painter.layout_job(bold_job);
                painter.galley(pos + egui::vec2(0.7 * scale, 0.0), bold_galley, col);
            }

            let job = build_text_layout_job(
                &render_block.content,
                font_id,
                col,
                wrap_w,
                render_block.underline,
                render_block.strikethrough,
            );
            let galley = painter.layout_job(job);
            let box_h = galley
                .size()
                .y
                .max(render_block.height.unwrap_or(0.0) * sy)
                .max(render_block.font_size * 1.4 * scale);
            let text_rect = egui::Rect::from_min_size(
                pos,
                egui::vec2(galley.size().x.max(wrap_w), box_h),
            );
            painter.galley(pos, galley, col);

            if is_selected && transform.is_none() {
                push_handles(
                    &painter,
                    &mut text_resize_handles,
                    text_rect.expand(4.0),
                    box_h / scale,
                    block,
                );
            }
        }
    }

    // Número da página 1-indexed no rodapé
    painter.text(
        local_to_screen(PAGE_LOGICAL_WIDTH * 0.5, PAGE_LOGICAL_HEIGHT - 12.0),
        egui::Align2::CENTER_CENTER,
        format!("{}", page.number.get()),
        egui::FontId::proportional((11.0 * scale).max(7.0)),
        egui::Color32::from_rgb(120, 110, 96),
    );

    // Borda externa sutil da folha
    painter.rect_stroke(
        rect,
        rounding,
        egui::Stroke::new(
            0.8,
            if dark_mode {
                egui::Color32::from_rgb(78, 76, 72)
            } else {
                egui::Color32::from_rgb(198, 188, 170)
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Menu de contexto com botão direito
    response.context_menu(|ui| {
        ui.label(egui::RichText::new(format!("Página {}", page.number.get())).strong());
        ui.separator();
        if ui.button(format!("🖼 {}", strings.insert_image())).clicked() {
            ctx_action = PageContextAction::InsertImageFile(page.number);
            ui.close_menu();
        }
        if ui.button(format!("📋 {}", strings.paste_image())).clicked() {
            ctx_action = PageContextAction::PasteImageClipboard(page.number);
            ui.close_menu();
        }
        if vm.has_clipboard_content()
            && ui
                .button(format!("📋 {}", strings.paste_selection()))
                .clicked()
        {
            ctx_action = PageContextAction::PasteSelection(page.number);
            ui.close_menu();
        }
        ui.separator();
        if !vm.selection().is_empty() && vm.selection().page == Some(page.number) {
            if ui
                .button(format!("📄 {}", strings.copy_selection()))
                .clicked()
            {
                let _ = vm.dispatch(NotebookCommand::CopySelection);
                ui.close_menu();
            }
            if ui.button(format!("⟲ {}", strings.transform())).clicked() {
                ctx_action = PageContextAction::StartTransform(page.number);
                ui.close_menu();
            }
            if ui.button("🗑 Apagar seleção (Del)").clicked() {
                let _ = vm.dispatch(NotebookCommand::DeleteSelection);
                ui.close_menu();
            }
        }
        if ui.button("Selecionar tudo (Ctrl+A)").clicked() {
            let _ = vm.dispatch(NotebookCommand::SelectAllOnPage(page.number));
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(vm.can_undo(), egui::Button::new(format!("↩ {}", strings.undo())))
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::Undo);
            ui.close_menu();
        }
        if ui
            .add_enabled(vm.can_redo(), egui::Button::new(format!("↪ {}", strings.redo())))
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::Redo);
            ui.close_menu();
        }
    });

    // Captura imediata de eventos de ponteiro (sem esperar drag threshold para Wacom Intuos!)
    let (primary_pressed, primary_down, primary_released, pointer_pos) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.pointer.latest_pos(),
        )
    });
    let pointer_in_rect = pointer_pos.filter(|p| rect.contains(*p));
    if primary_pressed && pointer_in_rect.is_some() {
        *last_focused_page = Some(page.number);
    }

    // Interação prioritária com overlay de Transformação (Ctrl+T)
    if let Some(tr) = active_transform.as_mut() {
        if tr.page == page.number {
            let center_local = (tr.center.0 + tr.dx, tr.center.1 + tr.dy);
            let center_screen = local_to_screen(center_local.0, center_local.1);
            let cx = center_screen.x;
            let cy = center_screen.y;
            let hw = tr.half_size.0 * tr.scale_x.abs().max(0.15) * sx;
            let hh = tr.half_size.1 * tr.scale_y.abs().max(0.15) * sy;
            let cos_a = tr.angle_rad.cos();
            let sin_a = tr.angle_rad.sin();
            let rot = |lx: f32, ly: f32| {
                egui::pos2(cx + lx * cos_a - ly * sin_a, cy + lx * sin_a + ly * cos_a)
            };
            let nw = rot(-hw, -hh);
            let ne = rot(hw, -hh);
            let se = rot(hw, hh);
            let sw = rot(-hw, hh);
            let top_mid = rot(0.0, -hh);
            let rot_handle = rot(0.0, -hh - 26.0);

            let stroke_blue = egui::Stroke::new(1.5, egui::Color32::from_rgb(56, 132, 244));
            painter.add(egui::Shape::closed_line(vec![nw, ne, se, sw], stroke_blue));
            painter.line_segment([top_mid, rot_handle], stroke_blue);
            painter.circle_filled(rot_handle, 6.0, egui::Color32::from_rgb(245, 190, 95));
            painter.circle_stroke(rot_handle, 6.0, stroke_blue);
            for corner in [nw, ne, se, sw] {
                painter.rect_filled(
                    egui::Rect::from_center_size(corner, egui::vec2(10.0, 10.0)),
                    2.0,
                    egui::Color32::from_rgb(56, 132, 244),
                );
            }

            if primary_pressed {
                if let Some(pos) = pointer_pos {
                    let local = screen_to_local(pos);
                    let handle = if pos.distance(rot_handle) <= 12.0 {
                        Some(TransformHandle::Rotate)
                    } else if pos.distance(nw) <= 10.0 {
                        Some(TransformHandle::ScaleNW)
                    } else if pos.distance(ne) <= 10.0 {
                        Some(TransformHandle::ScaleNE)
                    } else if pos.distance(sw) <= 10.0 {
                        Some(TransformHandle::ScaleSW)
                    } else if pos.distance(se) <= 10.0 {
                        Some(TransformHandle::ScaleSE)
                    } else if pos.distance(center_screen) <= hw.max(hh) + 12.0 {
                        Some(TransformHandle::Move)
                    } else {
                        None
                    };
                    if let Some(h) = handle {
                        tr.dragging = Some(h);
                        tr.drag_start_pointer = local;
                        tr.drag_orig_dx = tr.dx;
                        tr.drag_orig_dy = tr.dy;
                        tr.drag_orig_sx = tr.scale_x;
                        tr.drag_orig_sy = tr.scale_y;
                        tr.drag_orig_angle = tr.angle_rad;
                    }
                }
            } else if primary_down {
                if let (Some(h), Some(pos)) = (tr.dragging, pointer_pos) {
                    let local = screen_to_local(pos);
                    let ddx = local.0 - tr.drag_start_pointer.0;
                    let ddy = local.1 - tr.drag_start_pointer.1;
                    match h {
                        TransformHandle::Move => {
                            tr.dx = tr.drag_orig_dx + ddx;
                            tr.dy = tr.drag_orig_dy + ddy;
                        }
                        TransformHandle::Rotate => {
                            let c_local = (tr.center.0 + tr.dx, tr.center.1 + tr.dy);
                            let a0 = (tr.drag_start_pointer.1 - c_local.1)
                                .atan2(tr.drag_start_pointer.0 - c_local.0);
                            let a1 = (local.1 - c_local.1).atan2(local.0 - c_local.0);
                            tr.angle_rad = tr.drag_orig_angle + (a1 - a0);
                        }
                        TransformHandle::ScaleSE | TransformHandle::ScaleNE => {
                            tr.scale_x = (tr.drag_orig_sx + ddx / tr.half_size.0.max(12.0)).clamp(0.2, 5.0);
                            tr.scale_y = (tr.drag_orig_sy
                                + if h == TransformHandle::ScaleSE { ddy } else { -ddy }
                                    / tr.half_size.1.max(12.0))
                            .clamp(0.2, 5.0);
                        }
                        TransformHandle::ScaleSW | TransformHandle::ScaleNW => {
                            tr.scale_x = (tr.drag_orig_sx - ddx / tr.half_size.0.max(12.0)).clamp(0.2, 5.0);
                            tr.scale_y = (tr.drag_orig_sy
                                + if h == TransformHandle::ScaleSW { ddy } else { -ddy }
                                    / tr.half_size.1.max(12.0))
                            .clamp(0.2, 5.0);
                        }
                    }
                }
            } else if primary_released {
                tr.dragging = None;
            }

            let (enter, esc) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if enter {
                let done = active_transform.take().unwrap();
                let _ = vm.dispatch(NotebookCommand::TransformSelection {
                    page: done.page,
                    center_x: done.center.0,
                    center_y: done.center.1,
                    dx: done.dx,
                    dy: done.dy,
                    scale_x: done.scale_x,
                    scale_y: done.scale_y,
                    angle_rad: done.angle_rad,
                });
            } else if esc {
                *active_transform = None;
            }
            return ctx_action;
        }
    }

    // Interação prioritária com redimensionamento de imagem
    if let Some(ir) = active_image_resize.as_mut() {
        if ir.page == page.number {
            if primary_down {
                if let Some(pos) = pointer_pos {
                    let local = screen_to_local(pos);
                    let dx = local.0 - ir.start_pointer.0;
                    let dy = local.1 - ir.start_pointer.1;
                    ir.current_w = (ir.orig_w + dx).max(24.0);
                    ir.current_h = (ir.orig_h + dy).max(24.0);
                }
            }
            if primary_released {
                let done = active_image_resize.take().unwrap();
                let rot = vm
                    .notebook()
                    .page(done.page)
                    .and_then(|p| p.layers.images.iter().find(|i| i.id == done.id))
                    .map(|i| i.rotation_rad)
                    .unwrap_or(0.0);
                let _ = vm.dispatch(NotebookCommand::TransformImage {
                    page: done.page,
                    id: done.id,
                    x: done.orig_x,
                    y: done.orig_y,
                    width: done.current_w,
                    height: done.current_h,
                    rotation_rad: rot,
                });
            }
            return ctx_action;
        }
    }
    if primary_pressed {
        if let Some(pos) = pointer_in_rect {
            for (img_id, del_rect) in &image_delete_buttons {
                if del_rect.contains(pos) {
                    let _ = vm.dispatch(NotebookCommand::SelectImage {
                        page: page.number,
                        id: *img_id,
                    });
                    let _ = vm.dispatch(NotebookCommand::DeleteSelection);
                    return ctx_action;
                }
            }
            for (img_id, handle_rect, (x, y, w, h, _rot)) in &image_resize_handles {
                if handle_rect.contains(pos) {
                    *active_image_resize = Some(ActiveImageResize {
                        page: page.number,
                        id: *img_id,
                        start_pointer: screen_to_local(pos),
                        orig_x: *x,
                        orig_y: *y,
                        orig_w: *w,
                        orig_h: *h,
                        current_w: *w,
                        current_h: *h,
                    });
                    return ctx_action;
                }
            }
            // Clicar diretamente numa imagem seleciona-a quando em ferramenta de seleção/mover
            if matches!(
                vm.active_tool(),
                ToolKind::Move | ToolKind::RectSelect | ToolKind::LassoSelect
            ) {
                for (img_id, hit_rect) in image_hit_rects.iter().rev() {
                    if hit_rect.contains(pos) {
                        let _ = vm.dispatch(NotebookCommand::SelectImage {
                            page: page.number,
                            id: *img_id,
                        });
                        if matches!(vm.active_tool(), ToolKind::Move) {
                            let (lx, ly) = screen_to_local(pos);
                            *active_move_drag = Some(ActiveMoveDrag {
                                page: page.number,
                                start: (lx, ly),
                                current: (lx, ly),
                            });
                        }
                        return ctx_action;
                    }
                }
            }
        }
    }

    // Interação prioritária com divisórias de tabela (redimensionar linhas e colunas)
    if let Some(td) = active_table_divider.as_mut() {
        if td.page == page.number {
            if primary_down {
                if let Some(pos) = pointer_pos {
                    let cur = if td.is_col { pos.x } else { pos.y };
                    let delta_screen = cur - td.last_pointer;
                    let delta = if td.is_col {
                        delta_screen / sx
                    } else {
                        delta_screen / sy
                    };
                    if delta_screen.abs() > 0.5 {
                        let _ = vm.dispatch(NotebookCommand::ResizeTableDivider {
                            page: td.page,
                            id: td.id,
                            is_col: td.is_col,
                            index: td.index,
                            delta,
                        });
                        td.last_pointer = cur;
                    }
                }
            }
            if primary_released {
                *active_table_divider = None;
            }
            return ctx_action;
        }
    }
    if let Some(pos) = pointer_in_rect {
        for (tbl_id, is_col, idx, hit_rect) in &table_dividers {
            if hit_rect.contains(pos) {
                ui.ctx().set_cursor_icon(if *is_col {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
                if primary_pressed {
                    *active_table_divider = Some(ActiveTableDividerDrag {
                        page: page.number,
                        id: *tbl_id,
                        is_col: *is_col,
                        index: *idx,
                        last_pointer: if *is_col { pos.x } else { pos.y },
                    });
                    return ctx_action;
                }
            }
        }
    }

    // Interação prioritária com alças de mover/redimensionar caixa de texto selecionada
    if let Some(tr) = active_text_transform.as_mut() {
        if tr.page == page.number {
            if primary_down {
                if let Some(pos) = pointer_pos {
                    let (lx, ly) = screen_to_local(pos);
                    let dx = lx - tr.start_pointer.0;
                    let dy = ly - tr.start_pointer.1;
                    match tr.kind {
                        TextTransformKind::Move => {
                            tr.current_x = (tr.orig_x + dx).clamp(4.0, PAGE_LOGICAL_WIDTH - 40.0);
                            tr.current_y = (tr.orig_y + dy).clamp(4.0, PAGE_LOGICAL_HEIGHT - 24.0);
                        }
                        TextTransformKind::ResizeWidth => {
                            tr.current_width = (tr.orig_width + dx)
                                .clamp(60.0, (PAGE_LOGICAL_WIDTH - tr.orig_x - 8.0).max(60.0));
                        }
                        TextTransformKind::ResizeHeight => {
                            tr.current_height = (tr.orig_height + dy)
                                .clamp(24.0, (PAGE_LOGICAL_HEIGHT - tr.orig_y - 16.0).max(24.0));
                        }
                        TextTransformKind::ResizeBoth => {
                            tr.current_width = (tr.orig_width + dx)
                                .clamp(60.0, (PAGE_LOGICAL_WIDTH - tr.orig_x - 8.0).max(60.0));
                            tr.current_height = (tr.orig_height + dy)
                                .clamp(24.0, (PAGE_LOGICAL_HEIGHT - tr.orig_y - 16.0).max(24.0));
                        }
                    }
                }
            }
            if primary_released {
                let tr = active_text_transform.take().unwrap();
                let new_height = match tr.kind {
                    TextTransformKind::ResizeHeight | TextTransformKind::ResizeBoth => {
                        Some(tr.current_height)
                    }
                    _ => vm
                        .notebook()
                        .page(tr.page)
                        .and_then(|p| p.layers.text_blocks.iter().find(|b| b.id == tr.id))
                        .and_then(|b| b.height),
                };
                let _ = vm.dispatch(NotebookCommand::TransformTextBox {
                    page: tr.page,
                    id: tr.id,
                    x: tr.current_x,
                    y: tr.current_y,
                    width: tr.current_width,
                    height: new_height,
                });
                if let Some(edit) = inline_edit.as_mut() {
                    if edit.page == tr.page && edit.id == tr.id {
                        edit.just_opened = true;
                    }
                }
            }
            return ctx_action;
        }
    }

    if primary_pressed {
        if let Some(pos) = pointer_in_rect {
            let local_pt = screen_to_local(pos);
            for h in &text_resize_handles {
                let kind = if h.corner_h.contains(pos) {
                    Some(TextTransformKind::ResizeBoth)
                } else if h.right_h.contains(pos) {
                    Some(TextTransformKind::ResizeWidth)
                } else if h.bottom_h.contains(pos) {
                    Some(TextTransformKind::ResizeHeight)
                } else if h.move_h.contains(pos) {
                    Some(TextTransformKind::Move)
                } else {
                    None
                };
                if let Some(kind) = kind {
                    let init_h = h.block.height.unwrap_or(h.rendered_height);
                    *active_text_transform = Some(ActiveTextTransform {
                        page: page.number,
                        id: h.id,
                        kind,
                        start_pointer: local_pt,
                        orig_x: h.block.x,
                        orig_y: h.block.y,
                        orig_width: h.block.width,
                        orig_height: init_h,
                        current_x: h.block.x,
                        current_y: h.block.y,
                        current_width: h.block.width,
                        current_height: init_h,
                    });
                    return ctx_action;
                }
            }
        }
    }

    // Clique em links externos em blocos de texto (quando não está a editar o bloco)
    if response.clicked() && inline_edit.is_none() {
        if let Some(pos) = pointer_in_rect {
            for block in &page.layers.text_blocks {
                let urls: Vec<String> = split_text_with_urls(&block.content)
                    .into_iter()
                    .filter(|(_, is_url)| *is_url)
                    .map(|(u, _)| normalize_external_url(u))
                    .collect();
                if urls.is_empty() {
                    continue;
                }
                let b_rect = measure_text_block_rect(&painter, block, rect.min, sx, sy, scale);
                if b_rect.expand(3.0).contains(pos)
                    && matches!(vm.active_tool(), ToolKind::Move | ToolKind::RectSelect | ToolKind::Pen { .. })
                {
                    if let Some(url) = urls.first() {
                        open_url_in_browser(url);
                        return ctx_action;
                    }
                }
            }
        }
    }

    // 5. Interação com ferramenta ativa
    match vm.active_tool().clone() {
        ToolKind::Pen { color, width } => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let (lx, ly) = screen_to_local(pos);
                    let local = StrokePoint {
                        x: lx,
                        y: ly,
                        pressure: 1.0,
                    };
                    *active_stroke = Some((page.number, vec![local]));
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some((stroke_page, pts)) = active_stroke.as_mut() {
                        if *stroke_page == page.number {
                            let (lx, ly) = screen_to_local(pos);
                            let local = StrokePoint {
                                x: lx,
                                y: ly,
                                pressure: 1.0,
                            };
                            let min_d = 0.5 / scale.max(0.001);
                            let should_push = pts.last().is_none_or(|prev| {
                                let dx = prev.x - local.x;
                                let dy = prev.y - local.y;
                                dx * dx + dy * dy >= min_d * min_d
                            });
                            if should_push {
                                pts.push(local);
                            }
                        }
                    }
                }
            }

            if let Some((stroke_page, pts)) = active_stroke.as_ref() {
                if *stroke_page == page.number {
                    if pts.len() == 1 {
                        painter.circle_filled(
                            local_to_screen(pts[0].x, pts[0].y),
                            (width * scale * 0.5).max(1.0),
                            to_egui_color(color),
                        );
                    } else if pts.len() >= 2 {
                        let smoothed = smooth_stroke_points(pts, 5);
                        let screen_pts: Vec<egui::Pos2> = smoothed
                            .into_iter()
                            .map(|(px, py)| local_to_screen(px, py))
                            .collect();
                        painter.add(egui::Shape::line(
                            screen_pts,
                            egui::Stroke::new((width * scale).max(0.6), to_egui_color(color)),
                        ));
                    }
                }
            }

            if primary_released {
                if let Some((stroke_page, _)) = active_stroke.as_ref() {
                    if *stroke_page == page.number {
                        if let Some((sp, pts)) = active_stroke.take() {
                            let _ = vm.dispatch(NotebookCommand::CommitStroke {
                                page: sp,
                                points: pts,
                            });
                        }
                    }
                }
            }
        }
        ToolKind::Highlighter { color, width } => {
            let preview_col = egui::Color32::from_rgba_unmultiplied(
                color.r,
                color.g,
                color.b,
                color.a.min(110),
            );
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let (lx, ly) = screen_to_local(pos);
                    let local = StrokePoint {
                        x: lx,
                        y: ly,
                        pressure: 1.0,
                    };
                    *active_stroke = Some((page.number, vec![local]));
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some((stroke_page, pts)) = active_stroke.as_mut() {
                        if *stroke_page == page.number {
                            let (lx, ly) = screen_to_local(pos);
                            let local = StrokePoint {
                                x: lx,
                                y: ly,
                                pressure: 1.0,
                            };
                            let min_d = 0.5 / scale.max(0.001);
                            let should_push = pts.last().is_none_or(|prev| {
                                let dx = prev.x - local.x;
                                let dy = prev.y - local.y;
                                dx * dx + dy * dy >= min_d * min_d
                            });
                            if should_push {
                                pts.push(local);
                            }
                        }
                    }
                }
            }
            if let Some((stroke_page, pts)) = active_stroke.as_ref() {
                if *stroke_page == page.number && pts.len() >= 2 {
                    let smoothed = smooth_stroke_points(pts, 4);
                    let screen_pts: Vec<egui::Pos2> = smoothed
                        .into_iter()
                        .map(|(px, py)| local_to_screen(px, py))
                        .collect();
                    painter.add(egui::Shape::line(
                        screen_pts,
                        egui::Stroke::new((width * scale).max(0.6), preview_col),
                    ));
                }
            }
            if primary_released {
                if active_stroke
                    .as_ref()
                    .is_some_and(|(sp, _)| *sp == page.number)
                {
                    if let Some((sp, pts)) = active_stroke.take() {
                        let _ = vm.dispatch(NotebookCommand::CommitStroke {
                            page: sp,
                            points: pts,
                        });
                    }
                }
            }
        }
        ToolKind::Shape {
            kind,
            color,
            width,
            filled,
        } => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let pt = screen_to_local(pos);
                    *active_shape = Some(ActiveShapeDrag {
                        page: page.number,
                        kind,
                        filled,
                        start: pt,
                        current: pt,
                    });
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(s) = active_shape.as_mut() {
                        if s.page == page.number {
                            s.current = screen_to_local(pos);
                        }
                    }
                }
            }
            if let Some(s) = active_shape.as_ref() {
                if s.page == page.number {
                    let preview = generate_shape_points(s.kind, s.start, s.current);
                    let temp = Stroke {
                        id: core_model::StrokeId(0),
                        color,
                        width,
                        smooth: false,
                        is_highlighter: false,
                        filled: s.filled && matches!(s.kind, ShapeKind::Rectangle | ShapeKind::Circle),
                        points: preview,
                    };
                    draw_single_stroke(
                        &painter,
                        &temp,
                        rect,
                        0.0,
                        0.0,
                        None,
                        false,
                        sx,
                        sy,
                        scale,
                    );
                }
            }
            if primary_released {
                if active_shape.as_ref().is_some_and(|s| s.page == page.number) {
                    if let Some(s) = active_shape.take() {
                        let dx = s.current.0 - s.start.0;
                        let dy = s.current.1 - s.start.1;
                        if dx * dx + dy * dy >= 4.0 {
                            let pts = generate_shape_points(s.kind, s.start, s.current);
                            let _ = vm.dispatch(NotebookCommand::CommitStroke {
                                page: s.page,
                                points: pts,
                            });
                        }
                    }
                }
            }
        }
        ToolKind::Table {
            rows,
            cols,
            color,
            stroke_width,
        } => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let pt = screen_to_local(pos);
                    *active_table = Some(ActiveTableDrag {
                        page: page.number,
                        rows,
                        cols,
                        color,
                        stroke_width,
                        start: pt,
                        current: pt,
                    });
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(t) = active_table.as_mut() {
                        if t.page == page.number {
                            t.current = screen_to_local(pos);
                        }
                    }
                }
            }
            if let Some(t) = active_table.as_ref() {
                if t.page == page.number {
                    let tl = local_to_screen(
                        t.start.0.min(t.current.0),
                        t.start.1.min(t.current.1),
                    );
                    let x0 = tl.x;
                    let y0 = tl.y;
                    let w = (t.current.0 - t.start.0).abs() * sx;
                    let h = (t.current.1 - t.start.1).abs() * sy;
                    let st = egui::Stroke::new(
                        (t.stroke_width * scale).max(0.6),
                        to_egui_color(t.color),
                    );
                    let pr = egui::Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(w, h));
                    painter.rect_stroke(pr, 0.0, st, egui::StrokeKind::Middle);
                    for c in 1..t.cols {
                        let x = x0 + w * (c as f32 / t.cols as f32);
                        painter.line_segment([egui::pos2(x, y0), egui::pos2(x, y0 + h)], st);
                    }
                    for r in 1..t.rows {
                        let y = y0 + h * (r as f32 / t.rows as f32);
                        painter.line_segment([egui::pos2(x0, y), egui::pos2(x0 + w, y)], st);
                    }
                }
            }
            if primary_released {
                if active_table.as_ref().is_some_and(|t| t.page == page.number) {
                    if let Some(t) = active_table.take() {
                        let x = t.start.0.min(t.current.0);
                        let y = t.start.1.min(t.current.1);
                        let w = (t.current.0 - t.start.0).abs();
                        let h = (t.current.1 - t.start.1).abs();
                        if w >= 24.0 && h >= 18.0 {
                            let _ = vm.dispatch(NotebookCommand::AddTable {
                                page: t.page,
                                x,
                                y,
                                width: w,
                                height: h,
                                rows: t.rows,
                                cols: t.cols,
                                color: t.color,
                                stroke_width: t.stroke_width,
                            });
                        }
                    }
                }
            }
        }
        ToolKind::Eraser { radius, mode } => {
            if let Some(pos) = pointer_in_rect {
                let ring_color = match mode {
                    EraserMode::WholeStroke => egui::Color32::from_rgba_unmultiplied(210, 60, 60, 160),
                    EraserMode::Area => egui::Color32::from_rgba_unmultiplied(56, 132, 244, 175),
                };
                painter.circle_stroke(
                    pos,
                    (radius * scale).max(2.0),
                    egui::Stroke::new(1.2, ring_color),
                );
                if primary_down {
                    let (lx, ly) = screen_to_local(pos);
                    let _ = vm.dispatch(NotebookCommand::EraseAt {
                        page: page.number,
                        x: lx,
                        y: ly,
                    });
                }
            }
        }
        ToolKind::Text { .. } => {
            if response.clicked() {
                if let Some(pos) = pointer_in_rect {
                    let (lx, ly) = screen_to_local(pos);
                    let hit_existing = page.layers.text_blocks.iter().find(|b| {
                        let b_rect =
                            measure_text_block_rect(&painter, b, rect.min, sx, sy, scale);
                        b_rect.expand(4.0).contains(pos)
                    });
                    if let Some(existing) = hit_existing {
                        let _ = vm.dispatch(NotebookCommand::SelectTextBox {
                            page: page.number,
                            id: existing.id,
                        });
                        *inline_edit = Some(InlineTextEdit {
                            page: page.number,
                            id: existing.id,
                            buffer: existing.content.clone(),
                            just_opened: true,
                        });
                    } else {
                        let _ = vm.dispatch(NotebookCommand::AddTextBox {
                            page: page.number,
                            x: lx,
                            y: ly,
                            width: 220.0,
                            content: String::new(),
                        });
                        if let Some(new_id) = vm.take_last_created_text_id() {
                            let _ = vm.dispatch(NotebookCommand::SelectTextBox {
                                page: page.number,
                                id: new_id,
                            });
                            *inline_edit = Some(InlineTextEdit {
                                page: page.number,
                                id: new_id,
                                buffer: String::new(),
                                just_opened: true,
                            });
                        }
                    }
                }
            }
        }
        ToolKind::RectSelect => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let pt = screen_to_local(pos);
                    *active_sel_drag = Some(ActiveSelectionDrag::Rect {
                        page: page.number,
                        start: pt,
                        current: pt,
                    });
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(ActiveSelectionDrag::Rect {
                        page: sp,
                        current,
                        ..
                    }) = active_sel_drag.as_mut()
                    {
                        if *sp == page.number {
                            *current = screen_to_local(pos);
                        }
                    }
                }
            }
            if let Some(ActiveSelectionDrag::Rect {
                page: sp,
                start,
                current,
            }) = active_sel_drag.as_ref()
            {
                if *sp == page.number {
                    let sel_rect = egui::Rect::from_two_pos(
                        local_to_screen(start.0, start.1),
                        local_to_screen(current.0, current.1),
                    );
                    painter.rect_filled(
                        sel_rect,
                        0.0,
                        egui::Color32::from_rgba_unmultiplied(56, 132, 244, 28),
                    );
                    painter.rect_stroke(
                        sel_rect,
                        0.0,
                        egui::Stroke::new(1.2, egui::Color32::from_rgb(56, 132, 244)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            if primary_released {
                if active_sel_drag
                    .as_ref()
                    .is_some_and(|d| matches!(d, ActiveSelectionDrag::Rect { page: sp, .. } if *sp == page.number))
                {
                    if let Some(ActiveSelectionDrag::Rect {
                        page: sp,
                        start,
                        current,
                    }) = active_sel_drag.take()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectByRect {
                            page: sp,
                            min_x: start.0,
                            min_y: start.1,
                            max_x: current.0,
                            max_y: current.1,
                        });
                    }
                }
            }
        }
        ToolKind::LassoSelect => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let pt = screen_to_local(pos);
                    *active_sel_drag = Some(ActiveSelectionDrag::Lasso {
                        page: page.number,
                        points: vec![pt],
                    });
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(ActiveSelectionDrag::Lasso { page: sp, points }) =
                        active_sel_drag.as_mut()
                    {
                        if *sp == page.number {
                            points.push(screen_to_local(pos));
                        }
                    }
                }
            }
            if let Some(ActiveSelectionDrag::Lasso { page: sp, points }) = active_sel_drag.as_ref()
            {
                if *sp == page.number && points.len() >= 2 {
                    let mut screen_pts: Vec<egui::Pos2> = points
                        .iter()
                        .map(|(px, py)| local_to_screen(*px, *py))
                        .collect();
                    screen_pts.push(screen_pts[0]);
                    painter.add(egui::Shape::line(
                        screen_pts,
                        egui::Stroke::new(1.2, egui::Color32::from_rgb(56, 132, 244)),
                    ));
                }
            }
            if primary_released {
                if active_sel_drag
                    .as_ref()
                    .is_some_and(|d| matches!(d, ActiveSelectionDrag::Lasso { page: sp, .. } if *sp == page.number))
                {
                    if let Some(ActiveSelectionDrag::Lasso { page: sp, points }) =
                        active_sel_drag.take()
                    {
                        let _ = vm.dispatch(NotebookCommand::SelectByLasso {
                            page: sp,
                            polygon: points,
                        });
                    }
                }
            }
        }
        ToolKind::Move => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let (lx, ly) = screen_to_local(pos);
                    // Se nada estiver selecionado nesta página, seleciona o elemento sob o cursor
                    if vm.selection().page != Some(page.number) || vm.selection().is_empty() {
                        let _ = vm.dispatch(NotebookCommand::SelectByRect {
                            page: page.number,
                            min_x: lx - 14.0,
                            min_y: ly - 14.0,
                            max_x: lx + 14.0,
                            max_y: ly + 14.0,
                        });
                    }
                    if vm.selection().page == Some(page.number) && !vm.selection().is_empty() {
                        *active_move_drag = Some(ActiveMoveDrag {
                            page: page.number,
                            start: (lx, ly),
                            current: (lx, ly),
                        });
                    }
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(m) = active_move_drag.as_mut() {
                        if m.page == page.number {
                            m.current = screen_to_local(pos);
                        }
                    }
                }
            }
            if primary_released {
                if active_move_drag.as_ref().is_some_and(|m| m.page == page.number) {
                    if let Some(m) = active_move_drag.take() {
                        let _ = vm.dispatch(NotebookCommand::MoveSelection {
                            dx: m.current.0 - m.start.0,
                            dy: m.current.1 - m.start.1,
                        });
                    }
                }
            }
        }
    }

    ctx_action
}
