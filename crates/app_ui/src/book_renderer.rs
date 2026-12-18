use core_model::{
    ColorRgba, Page, PageNumber, PaperPattern, PaperStyle, StrokePoint, TextBlock, TextBlockId,
};
use core_vm::{
    generate_shape_points, smooth_stroke_points, BookAnimationState, EraserMode, GhostingResolver,
    NotebookCommand, NotebookViewModel, PageTurnDirection, ShapeKind, ToolKind,
};
use eframe::egui;

use crate::fonts::font_id_for;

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
    pub start: (f32, f32),
    pub current: (f32, f32),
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

/// Constrói um `LayoutJob` com formatação completa por linha (sublinhado, riscado, fonte e cor).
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
    let format = egui::TextFormat {
        font_id,
        color,
        underline: if underline {
            egui::Stroke::new(1.2, color)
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
    job.append(text, 0.0, format);
    job
}

fn measure_text_block_rect(
    painter: &egui::Painter,
    block: &TextBlock,
    page_origin: egui::Pos2,
) -> egui::Rect {
    let font_id = font_id_for(block.font_family.as_deref(), block.font_size);
    let col = to_egui_color(block.color);
    let wrap_w = block.width.max(80.0);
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
    let pos = egui::pos2(page_origin.x + block.x, page_origin.y + block.y);
    let size = egui::vec2(
        galley.size().x.max(wrap_w.min(80.0)),
        galley
            .size()
            .y
            .max(block.height.unwrap_or(0.0))
            .max(block.font_size * 1.4),
    );
    egui::Rect::from_min_size(pos, size)
}

/// Desenha a capa traseira e o stack de folhas por trás do livro aberto (igual a um caderno físico).
pub fn draw_book_backdrop_and_stack(
    painter: &egui::Painter,
    spread_rect: egui::Rect,
    cover_color: ColorRgba,
    paper: &PaperStyle,
) {
    let base = to_egui_color(paper.effective_base_color());
    let edge_border = egui::Color32::from_rgb(168, 156, 138);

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

    let base = to_egui_color(paper.effective_base_color());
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

fn draw_paper_pattern(painter: &egui::Painter, rect: egui::Rect, paper: &PaperStyle) {
    let line_col = to_egui_color(paper.line_color);
    let spacing = paper.line_spacing.max(12.0);
    let pad_x = 14.0;
    let pad_top = spacing + 8.0;

    match paper.pattern {
        PaperPattern::Ruled => {
            let mut y = rect.top() + pad_top;
            while y < rect.bottom() - 20.0 {
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + pad_x, y),
                        egui::pos2(rect.right() - pad_x, y),
                    ],
                    egui::Stroke::new(0.9, line_col),
                );
                y += spacing;
            }
        }
        PaperPattern::Grid => {
            let mut y = rect.top() + pad_top;
            while y < rect.bottom() - 16.0 {
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + pad_x, y),
                        egui::pos2(rect.right() - pad_x, y),
                    ],
                    egui::Stroke::new(0.75, line_col),
                );
                y += spacing;
            }
            let mut x = rect.left() + pad_x;
            while x < rect.right() - pad_x {
                painter.line_segment(
                    [
                        egui::pos2(x, rect.top() + pad_top),
                        egui::pos2(x, rect.bottom() - 18.0),
                    ],
                    egui::Stroke::new(0.75, line_col),
                );
                x += spacing;
            }
        }
        PaperPattern::DotGrid => {
            let mut y = rect.top() + pad_top;
            while y < rect.bottom() - 18.0 {
                let mut x = rect.left() + pad_x + 4.0;
                while x < rect.right() - pad_x {
                    painter.circle_filled(egui::pos2(x, y), 1.1, line_col);
                    x += spacing;
                }
                y += spacing;
            }
        }
        PaperPattern::MusicStaff => {
            let line_gap = (spacing * 0.28).clamp(5.0, 10.0);
            let staff_gap = (spacing * 1.45).max(26.0);
            let mut y = rect.top() + pad_top + 6.0;
            while y + line_gap * 4.0 < rect.bottom() - 24.0 {
                for i in 0..5 {
                    let ly = y + i as f32 * line_gap;
                    painter.line_segment(
                        [
                            egui::pos2(rect.left() + pad_x, ly),
                            egui::pos2(rect.right() - pad_x, ly),
                        ],
                        egui::Stroke::new(0.85, line_col),
                    );
                }
                y += line_gap * 4.0 + staff_gap;
            }
        }
        PaperPattern::Isometric => {
            let step = spacing.max(16.0);
            let dx = step * 0.8660254;
            let dy = step * 0.5;
            let top = rect.top() + pad_top;
            let bottom = rect.bottom() - 18.0;
            let left = rect.left() + pad_x;
            let right = rect.right() - pad_x;

            let mut x = left;
            while x <= right {
                painter.line_segment(
                    [egui::pos2(x, top), egui::pos2(x, bottom)],
                    egui::Stroke::new(0.6, line_col),
                );
                x += dx;
            }

            let h = bottom - top;
            let slope = dy / dx;
            let mut y0 = top - (right - left) * slope;
            while y0 <= bottom + (right - left) * slope {
                let p1 = egui::pos2(left, y0);
                let p2 = egui::pos2(right, y0 + (right - left) * slope);
                if p1.y.max(p2.y) >= top && p1.y.min(p2.y) <= bottom {
                    painter.line_segment([p1, p2], egui::Stroke::new(0.55, line_col));
                }
                let q1 = egui::pos2(left, y0);
                let q2 = egui::pos2(right, y0 - (right - left) * slope);
                if q1.y.max(q2.y) >= top && q1.y.min(q2.y) <= bottom && h > 0.0 {
                    painter.line_segment([q1, q2], egui::Stroke::new(0.55, line_col));
                }
                y0 += step;
            }
        }
        PaperPattern::Cornell => {
            let header_y = rect.top() + 52.0;
            let summary_y = (rect.bottom() - 90.0).max(header_y + 60.0);
            let cue_x = rect.left() + (rect.width() * 0.28).clamp(80.0, 150.0);
            let accent = paper
                .margin_color
                .map(to_egui_color)
                .unwrap_or(egui::Color32::from_rgba_unmultiplied(186, 92, 92, 165));

            painter.line_segment(
                [
                    egui::pos2(rect.left() + pad_x, header_y),
                    egui::pos2(rect.right() - pad_x, header_y),
                ],
                egui::Stroke::new(1.2, accent),
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left() + pad_x, summary_y),
                    egui::pos2(rect.right() - pad_x, summary_y),
                ],
                egui::Stroke::new(1.2, accent),
            );
            painter.line_segment(
                [egui::pos2(cue_x, header_y), egui::pos2(cue_x, summary_y)],
                egui::Stroke::new(1.2, accent),
            );

            let mut y = header_y + spacing;
            while y < summary_y - 6.0 {
                painter.line_segment(
                    [
                        egui::pos2(cue_x + 8.0, y),
                        egui::pos2(rect.right() - pad_x, y),
                    ],
                    egui::Stroke::new(0.8, line_col),
                );
                y += spacing;
            }
        }
        PaperPattern::Blank => {}
    }

    if paper.pattern != PaperPattern::Cornell {
        if let Some(margin) = paper.margin_color {
            let mx = rect.left() + 42.0;
            painter.line_segment(
                [egui::pos2(mx, rect.top()), egui::pos2(mx, rect.bottom())],
                egui::Stroke::new(1.1, to_egui_color(margin)),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_page_in_rect(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    active_stroke: &mut Option<(PageNumber, Vec<StrokePoint>)>,
    active_shape: &mut Option<ActiveShapeDrag>,
    active_sel_drag: &mut Option<ActiveSelectionDrag>,
    active_move_drag: &mut Option<ActiveMoveDrag>,
    active_text_transform: &mut Option<ActiveTextTransform>,
    inline_edit: &mut Option<InlineTextEdit>,
    last_focused_page: &mut Option<PageNumber>,
    paper_texture: Option<&egui::TextureHandle>,
    page: Page,
    paper: &PaperStyle,
    rect: egui::Rect,
    is_left: bool,
) {
    let response = ui.interact(
        rect,
        ui.id().with(("page", page.number.get())),
        egui::Sense::click_and_drag(),
    );
    let painter = ui.painter_at(rect);

    let rounding = if is_left {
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
    painter.rect_filled(rect, rounding, to_egui_color(paper.effective_base_color()));
    if let Some(tex) = paper_texture {
        let uv = egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2(
                (rect.width() / 256.0).max(1.0),
                (rect.height() / 256.0).max(1.0),
            ),
        );
        painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
    }
    draw_paper_pattern(&painter, rect, paper);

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
                    rect.right() - px
                } else {
                    rect.left() + px
                };
                egui::pos2(gx, rect.top() + py)
            })
            .collect();
            if pts.len() == 1 {
                painter.circle_filled(
                    pts[0],
                    (stroke.width * 0.5).max(0.8),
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
                        stroke.width,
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
    let move_delta = active_move_drag
        .as_ref()
        .filter(|m| m.page == page.number)
        .map(|m| (m.current.0 - m.start.0, m.current.1 - m.start.1))
        .unwrap_or((0.0, 0.0));

    // 3. Camada traços
    for stroke in &page.layers.strokes {
        let is_selected = is_sel_page && sel.strokes.contains(&stroke.id);
        let (dx, dy) = if is_selected { move_delta } else { (0.0, 0.0) };
        let pts: Vec<egui::Pos2> = if stroke.smooth {
            smooth_stroke_points(&stroke.points, 5)
        } else {
            stroke.points.iter().map(|p| (p.x, p.y)).collect()
        }
        .into_iter()
        .map(|(px, py)| egui::pos2(rect.left() + px + dx, rect.top() + py + dy))
        .collect();
        if pts.len() == 1 {
            painter.circle_filled(
                pts[0],
                (stroke.width * 0.5).max(1.0),
                to_egui_color(stroke.color),
            );
        } else if pts.len() >= 2 {
            painter.add(egui::Shape::line(
                pts.clone(),
                egui::Stroke::new(stroke.width, to_egui_color(stroke.color)),
            ));
        }

        if is_selected && !pts.is_empty() {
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

                let edit_pos = egui::pos2(rect.left() + cur_x, rect.top() + cur_y);
                let wrap_w = cur_w.max(120.0);
                let min_h = cur_h.max(block.font_size * 1.6);
                let font_id = font_id_for(block.font_family.as_deref(), block.font_size);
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
                    area_rect.height(),
                    block,
                );

                if committed {
                    let _ = vm.dispatch(NotebookCommand::UpdateTextBox {
                        page: edit.page,
                        id: edit.id,
                        content: edit.buffer.clone(),
                    });
                    *inline_edit = None;
                }
            }
        } else {
            let is_selected = is_sel_page && sel.texts.contains(&block.id);
            let mut render_block = block.clone();
            if let Some(tr) = active_text_transform
                .as_ref()
                .filter(|t| t.page == page.number && t.id == block.id)
            {
                render_block.x = tr.current_x;
                render_block.y = tr.current_y;
                render_block.width = tr.current_width;
                render_block.height = Some(tr.current_height);
            } else if is_selected {
                render_block.x += move_delta.0;
                render_block.y += move_delta.1;
            }

            let font_id = font_id_for(render_block.font_family.as_deref(), render_block.font_size);
            let col = to_egui_color(render_block.color);
            let pos = egui::pos2(rect.left() + render_block.x, rect.top() + render_block.y);
            let wrap_w = render_block.width.max(80.0);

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
                painter.galley(pos + egui::vec2(0.7, 0.0), bold_galley, col);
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
                .max(render_block.height.unwrap_or(0.0))
                .max(render_block.font_size * 1.4);
            let text_rect = egui::Rect::from_min_size(
                pos,
                egui::vec2(galley.size().x.max(wrap_w), box_h),
            );
            painter.galley(pos, galley, col);

            if is_selected {
                push_handles(
                    &painter,
                    &mut text_resize_handles,
                    text_rect.expand(4.0),
                    box_h,
                    block,
                );
            }
        }
    }

    // Número da página 1-indexed no rodapé
    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        format!("{}", page.number.get()),
        egui::FontId::proportional(11.0),
        egui::Color32::from_rgb(120, 110, 96),
    );

    // Borda externa sutil da folha
    painter.rect_stroke(
        rect,
        rounding,
        egui::Stroke::new(0.8, egui::Color32::from_rgb(198, 188, 170)),
        egui::StrokeKind::Inside,
    );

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

    // Interação prioritária com alças de mover/redimensionar caixa de texto selecionada
    if let Some(tr) = active_text_transform.as_mut() {
        if tr.page == page.number {
            if primary_down {
                if let Some(pos) = pointer_pos {
                    let lx = pos.x - rect.left();
                    let ly = pos.y - rect.top();
                    let dx = lx - tr.start_pointer.0;
                    let dy = ly - tr.start_pointer.1;
                    match tr.kind {
                        TextTransformKind::Move => {
                            tr.current_x = (tr.orig_x + dx).clamp(4.0, rect.width() - 40.0);
                            tr.current_y = (tr.orig_y + dy).clamp(4.0, rect.height() - 24.0);
                        }
                        TextTransformKind::ResizeWidth => {
                            tr.current_width = (tr.orig_width + dx).clamp(60.0, rect.width() - tr.orig_x - 8.0);
                        }
                        TextTransformKind::ResizeHeight => {
                            tr.current_height = (tr.orig_height + dy).clamp(24.0, rect.height() - tr.orig_y - 16.0);
                        }
                        TextTransformKind::ResizeBoth => {
                            tr.current_width = (tr.orig_width + dx).clamp(60.0, rect.width() - tr.orig_x - 8.0);
                            tr.current_height = (tr.orig_height + dy).clamp(24.0, rect.height() - tr.orig_y - 16.0);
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
            return;
        }
    }

    if primary_pressed {
        if let Some(pos) = pointer_in_rect {
            let local_pt = (pos.x - rect.left(), pos.y - rect.top());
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
                    return;
                }
            }
        }
    }

    // 5. Interação com ferramenta ativa
    match vm.active_tool().clone() {
        ToolKind::Pen { color, width } => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let local = StrokePoint {
                        x: pos.x - rect.left(),
                        y: pos.y - rect.top(),
                        pressure: 1.0,
                    };
                    *active_stroke = Some((page.number, vec![local]));
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some((stroke_page, pts)) = active_stroke.as_mut() {
                        if *stroke_page == page.number {
                            let local = StrokePoint {
                                x: pos.x - rect.left(),
                                y: pos.y - rect.top(),
                                pressure: 1.0,
                            };
                            let should_push = pts.last().is_none_or(|prev| {
                                let dx = prev.x - local.x;
                                let dy = prev.y - local.y;
                                dx * dx + dy * dy >= 0.25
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
                            egui::pos2(rect.left() + pts[0].x, rect.top() + pts[0].y),
                            (width * 0.5).max(1.0),
                            to_egui_color(color),
                        );
                    } else if pts.len() >= 2 {
                        let smoothed = smooth_stroke_points(pts, 5);
                        let screen_pts: Vec<egui::Pos2> = smoothed
                            .into_iter()
                            .map(|(px, py)| egui::pos2(rect.left() + px, rect.top() + py))
                            .collect();
                        painter.add(egui::Shape::line(
                            screen_pts,
                            egui::Stroke::new(width, to_egui_color(color)),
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
        ToolKind::Shape { kind, color, width } => {
            if primary_pressed {
                if let Some(pos) = pointer_in_rect {
                    let pt = (pos.x - rect.left(), pos.y - rect.top());
                    *active_shape = Some(ActiveShapeDrag {
                        page: page.number,
                        kind,
                        start: pt,
                        current: pt,
                    });
                }
            } else if primary_down {
                if let Some(pos) = pointer_in_rect {
                    if let Some(s) = active_shape.as_mut() {
                        if s.page == page.number {
                            s.current = (pos.x - rect.left(), pos.y - rect.top());
                        }
                    }
                }
            }
            if let Some(s) = active_shape.as_ref() {
                if s.page == page.number {
                    let preview = generate_shape_points(s.kind, s.start, s.current);
                    let screen_pts: Vec<egui::Pos2> = preview
                        .into_iter()
                        .map(|pt| egui::pos2(rect.left() + pt.x, rect.top() + pt.y))
                        .collect();
                    if screen_pts.len() >= 2 {
                        painter.add(egui::Shape::line(
                            screen_pts,
                            egui::Stroke::new(width, to_egui_color(color)),
                        ));
                    }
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
        ToolKind::Eraser { radius, mode } => {
            if let Some(pos) = pointer_in_rect {
                let ring_color = match mode {
                    EraserMode::WholeStroke => egui::Color32::from_rgba_unmultiplied(210, 60, 60, 160),
                    EraserMode::Area => egui::Color32::from_rgba_unmultiplied(56, 132, 244, 175),
                };
                painter.circle_stroke(pos, radius, egui::Stroke::new(1.2, ring_color));
                if primary_down {
                    let _ = vm.dispatch(NotebookCommand::EraseAt {
                        page: page.number,
                        x: pos.x - rect.left(),
                        y: pos.y - rect.top(),
                    });
                }
            }
        }
        ToolKind::Text { .. } => {
            if response.clicked() {
                if let Some(pos) = pointer_in_rect {
                    let lx = pos.x - rect.left();
                    let ly = pos.y - rect.top();
                    let hit_existing = page.layers.text_blocks.iter().find(|b| {
                        let b_rect = measure_text_block_rect(&painter, b, rect.min);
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
                    let pt = (pos.x - rect.left(), pos.y - rect.top());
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
                            *current = (pos.x - rect.left(), pos.y - rect.top());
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
                        egui::pos2(rect.left() + start.0, rect.top() + start.1),
                        egui::pos2(rect.left() + current.0, rect.top() + current.1),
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
                    let pt = (pos.x - rect.left(), pos.y - rect.top());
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
                            points.push((pos.x - rect.left(), pos.y - rect.top()));
                        }
                    }
                }
            }
            if let Some(ActiveSelectionDrag::Lasso { page: sp, points }) = active_sel_drag.as_ref()
            {
                if *sp == page.number && points.len() >= 2 {
                    let mut screen_pts: Vec<egui::Pos2> = points
                        .iter()
                        .map(|(px, py)| egui::pos2(rect.left() + px, rect.top() + py))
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
                    let lx = pos.x - rect.left();
                    let ly = pos.y - rect.top();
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
                            m.current = (pos.x - rect.left(), pos.y - rect.top());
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
}
