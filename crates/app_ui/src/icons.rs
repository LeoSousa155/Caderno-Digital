use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIcon {
    Pen,
    Highlighter,
    Eraser,
    Text,
    Shapes,
    Table,
    Image,
    RectSelect,
    Lasso,
    Move,
}

/// Botão compacto de barra de ferramentas com ícone vetorial desenhado por `egui::Painter`.
pub fn tool_icon_button(
    ui: &mut egui::Ui,
    selected: bool,
    icon: ToolIcon,
    tooltip: &str,
) -> egui::Response {
    let size = egui::vec2(30.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    let color = if selected {
        egui::Color32::from_rgb(245, 214, 148)
    } else if response.hovered() {
        egui::Color32::from_rgb(255, 250, 240)
    } else {
        egui::Color32::from_rgb(232, 224, 210)
    };
    let bg = if selected {
        egui::Color32::from_rgba_unmultiplied(72, 128, 208, 220)
    } else if response.hovered() {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    };
    ui.painter().rect_filled(rect, 5.0, bg);
    if selected {
        ui.painter().rect_stroke(
            rect,
            5.0,
            egui::Stroke::new(1.4, egui::Color32::from_rgb(160, 205, 255)),
            egui::StrokeKind::Inside,
        );
    }
    let _ = visuals;
    draw_tool_icon(ui.painter(), rect.shrink(5.5), icon, color);
    response.on_hover_text(tooltip)
}

pub fn draw_tool_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: ToolIcon,
    color: egui::Color32,
) {
    let c = rect.center();
    let s = egui::Stroke::new(1.6, color);
    match icon {
        ToolIcon::Pen => {
            // Caneta inclinada clássica
            let tip = egui::pos2(rect.left() + 2.0, rect.bottom() - 2.0);
            let body_end = egui::pos2(rect.right() - 2.0, rect.top() + 2.0);
            let mid1 = egui::pos2(rect.left() + 5.5, rect.bottom() - 3.5);
            let mid2 = egui::pos2(rect.left() + 3.5, rect.bottom() - 5.5);
            let top1 = egui::pos2(rect.right() - 1.5, rect.top() + 4.5);
            let top2 = egui::pos2(rect.right() - 4.5, rect.top() + 1.5);
            painter.line_segment([tip, mid1], s);
            painter.line_segment([tip, mid2], s);
            painter.line_segment([mid1, top1], s);
            painter.line_segment([mid2, top2], s);
            painter.line_segment([top1, top2], s);
            let _ = body_end;
        }
        ToolIcon::Highlighter => {
            // Marcador chanfrado semi-transparente
            let pts = vec![
                egui::pos2(rect.left() + 4.0, rect.bottom() - 4.0),
                egui::pos2(rect.right() - 5.0, rect.top() + 2.0),
                egui::pos2(rect.right() - 1.0, rect.top() + 6.0),
                egui::pos2(rect.left() + 8.0, rect.bottom() - 1.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts,
                color.linear_multiply(0.35),
                s,
            ));
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 1.0, rect.bottom() - 1.0),
                    egui::pos2(rect.left() + 7.5, rect.bottom() - 1.0),
                ],
                egui::Stroke::new(2.2, color),
            );
        }
        ToolIcon::Eraser => {
            // Borracha clássica inclinada em duas metades
            let p1 = egui::pos2(rect.left() + 1.5, rect.bottom() - 5.0);
            let p2 = egui::pos2(rect.right() - 6.0, rect.top() + 2.0);
            let p3 = egui::pos2(rect.right() - 1.0, rect.top() + 6.5);
            let p4 = egui::pos2(rect.left() + 6.5, rect.bottom() - 1.0);
            let m1 = p1.lerp(p2, 0.45);
            let m2 = p4.lerp(p3, 0.45);
            painter.add(egui::Shape::convex_polygon(
                vec![p1, m1, m2, p4],
                color.linear_multiply(0.28),
                egui::Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(vec![p1, p2, p3, p4], s));
            painter.line_segment([m1, m2], s);
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 5.5, rect.bottom() - 1.0),
                    egui::pos2(rect.right() - 1.0, rect.bottom() - 1.0),
                ],
                egui::Stroke::new(1.2, color.linear_multiply(0.6)),
            );
        }
        ToolIcon::Text => {
            // Ícone clássico de "T" com serifas subtis
            let top_y = rect.top() + 2.5;
            let bot_y = rect.bottom() - 2.0;
            painter.line_segment(
                [egui::pos2(rect.left() + 2.0, top_y), egui::pos2(rect.right() - 2.0, top_y)],
                egui::Stroke::new(2.0, color),
            );
            painter.line_segment(
                [egui::pos2(rect.left() + 2.0, top_y), egui::pos2(rect.left() + 2.0, top_y + 2.8)],
                s,
            );
            painter.line_segment(
                [egui::pos2(rect.right() - 2.0, top_y), egui::pos2(rect.right() - 2.0, top_y + 2.8)],
                s,
            );
            painter.line_segment(
                [egui::pos2(c.x, top_y), egui::pos2(c.x, bot_y)],
                egui::Stroke::new(2.0, color),
            );
            painter.line_segment(
                [egui::pos2(c.x - 3.5, bot_y), egui::pos2(c.x + 3.5, bot_y)],
                s,
            );
        }
        ToolIcon::Shapes => {
            // Quadrado sobreposto por um círculo
            let sq = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 1.0),
                egui::vec2(rect.width() * 0.62, rect.height() * 0.62),
            );
            painter.rect_stroke(sq, 1.0, s, egui::StrokeKind::Inside);
            let circ_center = egui::pos2(rect.right() - 5.2, rect.bottom() - 5.2);
            painter.circle_filled(circ_center, 4.9, color.linear_multiply(0.22));
            painter.circle_stroke(circ_center, 4.9, s);
        }
        ToolIcon::Table => {
            // Grade 3x3
            painter.rect_stroke(rect.shrink(0.5), 1.0, s, egui::StrokeKind::Inside);
            for i in 1..=2 {
                let t = i as f32 / 3.0;
                let x = rect.left() + rect.width() * t;
                let y = rect.top() + rect.height() * t;
                painter.line_segment(
                    [egui::pos2(x, rect.top() + 0.5), egui::pos2(x, rect.bottom() - 0.5)],
                    egui::Stroke::new(1.1, color),
                );
                painter.line_segment(
                    [egui::pos2(rect.left() + 0.5, y), egui::pos2(rect.right() - 0.5, y)],
                    egui::Stroke::new(1.1, color),
                );
            }
        }
        ToolIcon::Image => {
            // Moldura com montanha e sol
            painter.rect_stroke(rect.shrink(0.5), 1.5, s, egui::StrokeKind::Inside);
            painter.circle_filled(egui::pos2(rect.left() + 4.8, rect.top() + 4.8), 1.8, color);
            let mtn = vec![
                egui::pos2(rect.left() + 1.5, rect.bottom() - 2.0),
                egui::pos2(rect.left() + 6.0, rect.center().y + 1.0),
                egui::pos2(rect.left() + 9.0, rect.bottom() - 3.5),
                egui::pos2(rect.left() + 12.2, rect.center().y - 0.8),
                egui::pos2(rect.right() - 1.5, rect.bottom() - 2.0),
            ];
            painter.add(egui::Shape::line(mtn, egui::Stroke::new(1.3, color)));
        }
        ToolIcon::RectSelect => {
            // Retângulo tracejado
            let r = rect.shrink(1.5);
            let step = 3.2;
            let mut x = r.left();
            while x < r.right() {
                let x2 = (x + 1.8).min(r.right());
                painter.line_segment([egui::pos2(x, r.top()), egui::pos2(x2, r.top())], s);
                painter.line_segment([egui::pos2(x, r.bottom()), egui::pos2(x2, r.bottom())], s);
                x += step;
            }
            let mut y = r.top();
            while y < r.bottom() {
                let y2 = (y + 1.8).min(r.bottom());
                painter.line_segment([egui::pos2(r.left(), y), egui::pos2(r.left(), y2)], s);
                painter.line_segment([egui::pos2(r.right(), y), egui::pos2(r.right(), y2)], s);
                y += step;
            }
        }
        ToolIcon::Lasso => {
            // Laço verdadeiro: argola oval inclinada + nó + ponta de corda
            let loop_center = egui::pos2(c.x + 0.5, c.y - 1.5);
            let rx = rect.width() * 0.42;
            let ry = rect.height() * 0.29;
            let steps = 20;
            let loop_pts: Vec<egui::Pos2> = (0..=steps)
                .map(|i| {
                    let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                    let lx = rx * a.cos();
                    let ly = ry * a.sin();
                    let rot_x = lx * 0.94 - ly * 0.34;
                    let rot_y = lx * 0.34 + ly * 0.94;
                    egui::pos2(loop_center.x + rot_x, loop_center.y + rot_y)
                })
                .collect();
            painter.add(egui::Shape::line(loop_pts, s));
            // Nó e cauda do laço
            let knot = egui::pos2(c.x - 2.0, loop_center.y + ry * 0.95);
            painter.circle_filled(knot, 2.0, color);
            let tail = vec![
                knot,
                egui::pos2(knot.x - 1.5, rect.bottom() - 2.5),
                egui::pos2(knot.x + 2.2, rect.bottom() - 0.8),
            ];
            painter.add(egui::Shape::line(tail, s));
        }
        ToolIcon::Move => {
            // Seta em 4 direções
            let pad = 1.5;
            let top = egui::pos2(c.x, rect.top() + pad);
            let bot = egui::pos2(c.x, rect.bottom() - pad);
            let left = egui::pos2(rect.left() + pad, c.y);
            let right = egui::pos2(rect.right() - pad, c.y);
            painter.line_segment([top, bot], s);
            painter.line_segment([left, right], s);
            let d = 2.6;
            painter.line_segment([top, egui::pos2(top.x - d, top.y + d)], s);
            painter.line_segment([top, egui::pos2(top.x + d, top.y + d)], s);
            painter.line_segment([bot, egui::pos2(bot.x - d, bot.y - d)], s);
            painter.line_segment([bot, egui::pos2(bot.x + d, bot.y - d)], s);
            painter.line_segment([left, egui::pos2(left.x + d, left.y - d)], s);
            painter.line_segment([left, egui::pos2(left.x + d, left.y + d)], s);
            painter.line_segment([right, egui::pos2(right.x - d, right.y - d)], s);
            painter.line_segment([right, egui::pos2(right.x - d, right.y + d)], s);
        }
    }
}

/// Botão circular/pílula elegante com chevron vetorial (`<` ou `>`) para navegação e ordenação.
pub fn draw_chevron_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: egui::Id,
    point_left: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    let radius = rect.height().min(rect.width()) * 0.5;
    let fill = if !enabled {
        egui::Color32::from_rgba_unmultiplied(40, 34, 28, 70)
    } else if pressed {
        egui::Color32::from_rgba_unmultiplied(245, 214, 148, 220)
    } else if hovered {
        egui::Color32::from_rgba_unmultiplied(64, 50, 38, 235)
    } else {
        egui::Color32::from_rgba_unmultiplied(38, 30, 24, 195)
    };
    let border = if hovered {
        egui::Color32::from_rgb(245, 214, 148)
    } else if enabled {
        egui::Color32::from_rgba_unmultiplied(220, 200, 170, 140)
    } else {
        egui::Color32::from_rgba_unmultiplied(150, 140, 128, 60)
    };
    let arrow_col = if !enabled {
        egui::Color32::from_rgba_unmultiplied(180, 170, 158, 90)
    } else if pressed {
        egui::Color32::from_rgb(42, 30, 20)
    } else {
        egui::Color32::from_rgb(248, 236, 212)
    };

    if enabled {
        ui.painter().circle_filled(
            rect.center() + egui::vec2(0.0, 2.0),
            radius,
            egui::Color32::from_black_alpha(70),
        );
    }
    ui.painter().circle_filled(rect.center(), radius, fill);
    ui.painter().circle_stroke(
        rect.center(),
        radius,
        egui::Stroke::new(1.2, border),
    );

    let c = rect.center();
    let w = (radius * 0.28).max(3.5);
    let h = (radius * 0.44).max(5.5);
    let dir = if point_left { -1.0 } else { 1.0 };
    let tip = egui::pos2(c.x + dir * w, c.y);
    let top = egui::pos2(c.x - dir * w * 0.7, c.y - h);
    let bot = egui::pos2(c.x - dir * w * 0.7, c.y + h);
    ui.painter().add(egui::Shape::line(
        vec![top, tip, bot],
        egui::Stroke::new(2.1, arrow_col),
    ));

    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}
