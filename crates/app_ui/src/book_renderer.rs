use core_model::{
    ColorRgba, Page, PageNumber, PaperPattern, PaperStyle, StrokePoint, TextBlockId,
};
use core_vm::{
    smooth_stroke_points, BookAnimationState, GhostingResolver, NotebookCommand, NotebookViewModel,
    PageTurnDirection, ToolKind,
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

/// Estado transitório de edição inline de um bloco de texto sobre a folha.
pub struct InlineTextEdit {
    pub page: PageNumber,
    pub id: TextBlockId,
    pub buffer: String,
    pub just_opened: bool,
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

    // Sombra suave do livro sobre a mesa
    let drop_shadow = spread_rect.expand2(egui::vec2(14.0, 12.0)).translate(egui::vec2(0.0, 6.0));
    painter.rect_filled(drop_shadow, 14.0, egui::Color32::from_black_alpha(75));

    // Capa dura visível por trás das folhas
    let cover_rect = spread_rect.expand2(egui::vec2(8.0, 6.0));
    painter.rect_filled(cover_rect, 12.0, to_egui_color(cover_color));
    painter.rect_stroke(
        cover_rect,
        12.0,
        egui::Stroke::new(1.5, egui::Color32::from_rgb(24, 20, 18)),
        egui::StrokeKind::Inside,
    );

    // Stack de folhas por trás (4 camadas deslocadas nas bordas externas e inferior)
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
        [egui::pos2(cx, spread_rect.top()), egui::pos2(cx, spread_rect.bottom())],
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
    let cos_a = angle.cos(); // +1 -> -1
    let sin_a = angle.sin(); // 0 -> 1 -> 0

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

    // Sombra projetada na página por baixo da folha a virar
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
                    [egui::pos2(rect.left() + pad_x, y), egui::pos2(rect.right() - pad_x, y)],
                    egui::Stroke::new(0.9, line_col),
                );
                y += spacing;
            }
        }
        PaperPattern::Grid => {
            let mut y = rect.top() + pad_top;
            while y < rect.bottom() - 16.0 {
                painter.line_segment(
                    [egui::pos2(rect.left() + pad_x, y), egui::pos2(rect.right() - pad_x, y)],
                    egui::Stroke::new(0.75, line_col),
                );
                y += spacing;
            }
            let mut x = rect.left() + pad_x;
            while x < rect.right() - pad_x {
                painter.line_segment(
                    [egui::pos2(x, rect.top() + pad_top), egui::pos2(x, rect.bottom() - 18.0)],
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
        PaperPattern::Blank => {}
    }

    if let Some(margin) = paper.margin_color {
        let mx = rect.left() + 42.0;
        painter.line_segment(
            [egui::pos2(mx, rect.top()), egui::pos2(mx, rect.bottom())],
            egui::Stroke::new(1.1, to_egui_color(margin)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_page_in_rect(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    active_stroke: &mut Option<(PageNumber, Vec<StrokePoint>)>,
    active_sel_drag: &mut Option<ActiveSelectionDrag>,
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
        egui::CornerRadius { nw: 10, sw: 10, ne: 0, se: 0 }
    } else {
        egui::CornerRadius { nw: 0, ne: 10, se: 10, sw: 0 }
    };

    // 1. Camada fundo/textura procedural de fibras + pauta
    painter.rect_filled(rect, rounding, to_egui_color(paper.effective_base_color()));
    if let Some(tex) = paper_texture {
        let uv = egui::Rect::from_min_max(
            egui::pos2(0.0, 0.0),
            egui::pos2((rect.width() / 256.0).max(1.0), (rect.height() / 256.0).max(1.0)),
        );
        painter.image(tex.id(), rect, uv, egui::Color32::WHITE);
    }
    draw_paper_pattern(&painter, rect, paper);

    // 2. Camada ghosting sutil (verso da folha espelhado e suavizado)
    if let Some(ghost) = GhostingResolver::resolve(vm.notebook(), page.number) {
        let alpha = (ghost.opacity * 255.0).round() as u8;
        for stroke in &ghost.source_page.layers.strokes {
            let smoothed = smooth_stroke_points(&stroke.points, 4);
            let pts: Vec<egui::Pos2> = smoothed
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

    // 3. Camada traços (caneta suavizada com Catmull-Rom)
    for stroke in &page.layers.strokes {
        let smoothed = smooth_stroke_points(&stroke.points, 5);
        let pts: Vec<egui::Pos2> = smoothed
            .into_iter()
            .map(|(px, py)| egui::pos2(rect.left() + px, rect.top() + py))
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

        if is_sel_page && sel.strokes.contains(&stroke.id) && !pts.is_empty() {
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

    // 4. Camada blocos de texto (fontes do sistema + negrito/sublinhado/riscado + edição inline)
    for block in &page.layers.text_blocks {
        let is_editing_this = inline_edit
            .as_ref()
            .is_some_and(|e| e.page == page.number && e.id == block.id);

        if is_editing_this {
            if let Some(edit) = inline_edit.as_mut() {
                let edit_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + block.x, rect.top() + block.y),
                    egui::vec2(block.width.max(160.0), (block.font_size * 4.0).max(56.0)),
                );
                let mut committed = false;
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
                    let te = egui::TextEdit::multiline(&mut edit.buffer)
                        .font(font_id_for(block.font_family.as_deref(), block.font_size))
                        .text_color(to_egui_color(block.color))
                        .frame(false)
                        .desired_width(block.width.max(160.0));
                    let resp = ui.add(te);
                    if edit.just_opened {
                        resp.request_focus();
                        edit.just_opened = false;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) || resp.lost_focus() {
                        committed = true;
                    }
                });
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
            let font_id = font_id_for(block.font_family.as_deref(), block.font_size);
            let col = to_egui_color(block.color);
            let pos = egui::pos2(rect.left() + block.x, rect.top() + block.y);
            let galley = painter.layout(block.content.clone(), font_id, col, block.width.max(160.0));
            let text_rect = egui::Rect::from_min_size(pos, galley.size());
            painter.galley(pos, galley, col);

            if block.bold {
                let bold_galley = painter.layout(
                    block.content.clone(),
                    font_id_for(block.font_family.as_deref(), block.font_size),
                    col,
                    block.width.max(160.0),
                );
                painter.galley(pos + egui::vec2(0.7, 0.0), bold_galley, col);
            }
            if block.underline && text_rect.width() > 0.5 {
                let uy = text_rect.bottom() - 1.5;
                painter.line_segment(
                    [egui::pos2(text_rect.left(), uy), egui::pos2(text_rect.right(), uy)],
                    egui::Stroke::new(1.2, col),
                );
            }
            if block.strikethrough && text_rect.width() > 0.5 {
                let sy = text_rect.center().y;
                painter.line_segment(
                    [egui::pos2(text_rect.left(), sy), egui::pos2(text_rect.right(), sy)],
                    egui::Stroke::new(1.2, col),
                );
            }

            if is_sel_page && sel.texts.contains(&block.id) {
                let bb = text_rect.expand(3.0);
                painter.rect_stroke(
                    bb,
                    3.0,
                    egui::Stroke::new(1.2, egui::Color32::from_rgb(56, 132, 244)),
                    egui::StrokeKind::Outside,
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
        ToolKind::Eraser { .. } => {
            if primary_down {
                if let Some(pos) = pointer_in_rect {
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
                        lx >= b.x
                            && lx <= b.x + b.width.max(100.0)
                            && ly >= b.y
                            && ly <= b.y + b.font_size * 2.2
                    });
                    if let Some(existing) = hit_existing {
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
                            width: 240.0,
                            content: String::new(),
                        });
                        if let Some(new_id) = vm.take_last_created_text_id() {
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
                if let Some(ActiveSelectionDrag::Rect { page: sp, .. }) = active_sel_drag.as_ref() {
                    if *sp == page.number {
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
                if let Some(ActiveSelectionDrag::Lasso { page: sp, .. }) = active_sel_drag.as_ref()
                {
                    if *sp == page.number {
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
        }
    }
}
