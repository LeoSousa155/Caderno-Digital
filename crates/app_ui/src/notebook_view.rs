use core_model::{ColorRgba, PageNumber, PaperStyle, StrokePoint};
use core_vm::{BookAnimationState, NotebookCommand, NotebookViewModel};
use eframe::egui;

use crate::book_renderer::{
    draw_book_backdrop_and_stack, draw_center_fold_shadow, draw_page_in_rect,
    draw_page_turn_overlay, to_egui_color, ActiveMoveDrag, ActiveSelectionDrag, ActiveShapeDrag,
    ActiveTextTransform, InlineTextEdit,
};
use crate::bookshelf_ui::cover_color;
use crate::ribbon_ui::{draw_tabbed_ribbon, RibbonState};
use crate::textures::draw_wooden_desk_background;

pub struct NotebookViewContext<'a> {
    pub active_notebook: &'a mut Option<NotebookViewModel>,
    pub active_stroke: &'a mut Option<(PageNumber, Vec<StrokePoint>)>,
    pub active_shape: &'a mut Option<ActiveShapeDrag>,
    pub active_sel_drag: &'a mut Option<ActiveSelectionDrag>,
    pub active_move_drag: &'a mut Option<ActiveMoveDrag>,
    pub active_text_transform: &'a mut Option<ActiveTextTransform>,
    pub inline_edit: &'a mut Option<InlineTextEdit>,
    pub last_focused_page: &'a mut Option<PageNumber>,
    pub opening_origin_rect: &'a mut Option<egui::Rect>,
    pub ribbon: RibbonState<'a>,
}

pub struct NotebookViewResult {
    pub trigger_close: bool,
    pub closed_notebook: Option<core_model::Notebook>,
}

pub fn draw_notebook_view(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    view: &mut NotebookViewContext<'_>,
    get_paper_texture: &mut impl FnMut(&egui::Context, &PaperStyle) -> egui::TextureHandle,
) -> NotebookViewResult {
    draw_wooden_desk_background(ui.painter(), ui.max_rect());

    if let Some(vm) = view.active_notebook.as_mut() {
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
                let closed = view.active_notebook.take().map(|v| v.notebook().clone());
                *view.opening_origin_rect = None;
                return NotebookViewResult {
                    trigger_close: false,
                    closed_notebook: closed,
                };
            }
            BookAnimationState::Open => {}
        }
    }

    // Cross-fade suave entre a estante e a mesa durante abrir/fechar
    if let Some(vm) = view.active_notebook.as_ref() {
        let fade = match vm.animation() {
            BookAnimationState::Opening { progress } => 1.0 - progress.clamp(0.0, 1.0),
            BookAnimationState::Closing { progress } => progress.clamp(0.0, 1.0),
            _ => 0.0,
        };
        if fade > 0.01 {
            let alpha = (fade * 140.0).round() as u8;
            ui.painter()
                .rect_filled(ui.max_rect(), 0.0, egui::Color32::from_black_alpha(alpha));
        }
    }

    let trigger_close = {
        let Some(vm) = view.active_notebook.as_mut() else {
            return NotebookViewResult {
                trigger_close: false,
                closed_notebook: None,
            };
        };
        draw_tabbed_ribbon(ui, vm, &mut view.ribbon)
    };
    ui.add_space(10.0);

    let (left_num, anim_state, left_page, right_page, paper, cover_col): (
        PageNumber,
        BookAnimationState,
        Option<core_model::Page>,
        Option<core_model::Page>,
        PaperStyle,
        ColorRgba,
    ) = {
        let Some(vm) = view.active_notebook.as_ref() else {
            return NotebookViewResult {
                trigger_close,
                closed_notebook: None,
            };
        };
        let (l, r) = vm.active_spread();
        (
            l,
            vm.animation(),
            vm.notebook().page(l).cloned(),
            vm.notebook().page(r).cloned(),
            vm.notebook().paper_style.clone(),
            cover_color(&vm.notebook().cover),
        )
    };

    let paper_tex = get_paper_texture(ctx, &paper);
    let avail = ui.available_size();
    let target_w = (avail.x - 130.0).max(460.0);
    let target_h = (avail.y - 32.0).max(340.0);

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
        let start_rect = view.opening_origin_rect.unwrap_or_else(|| {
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

        let area_rect = ui.available_rect_before_wrap();
        let spread_rect =
            egui::Rect::from_center_size(area_rect.center(), egui::vec2(spread_w, spread_h));

        // Botões ◀ e ▶ ancorados em posições explícitas ao lado do livro
        let btn_size = egui::vec2(34.0, 34.0);
        let left_btn_rect = egui::Rect::from_center_size(
            egui::pos2(spread_rect.left() - 28.0, spread_rect.center().y),
            btn_size,
        );
        let right_btn_rect = egui::Rect::from_center_size(
            egui::pos2(spread_rect.right() + 28.0, spread_rect.center().y),
            btn_size,
        );

        if ui
            .put(
                left_btn_rect,
                egui::Button::new("◀").sense(if left_num.get() > 1 {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                }),
            )
            .clicked()
            && left_num.get() > 1
        {
            nav_cmd = Some(NotebookCommand::PreviousSpread);
        }

        draw_book_backdrop_and_stack(ui.painter(), spread_rect, cover_col, &paper);

        let left_rect = egui::Rect::from_min_size(spread_rect.min, egui::vec2(page_w, spread_h));
        let right_rect = egui::Rect::from_min_size(
            egui::pos2(spread_rect.left() + page_w, spread_rect.top()),
            egui::vec2(page_w, spread_h),
        );

        if let (Some(vm), Some(lp)) = (view.active_notebook.as_mut(), left_page) {
            draw_page_in_rect(
                ui,
                vm,
                view.active_stroke,
                view.active_shape,
                view.active_sel_drag,
                view.active_move_drag,
                view.active_text_transform,
                view.inline_edit,
                view.last_focused_page,
                Some(&paper_tex),
                lp,
                &paper,
                left_rect,
                true,
            );
        }
        if let (Some(vm), Some(rp)) = (view.active_notebook.as_mut(), right_page) {
            draw_page_in_rect(
                ui,
                vm,
                view.active_stroke,
                view.active_shape,
                view.active_sel_drag,
                view.active_move_drag,
                view.active_text_transform,
                view.inline_edit,
                view.last_focused_page,
                Some(&paper_tex),
                rp,
                &paper,
                right_rect,
                false,
            );
        }

        draw_center_fold_shadow(ui.painter(), spread_rect);
        draw_page_turn_overlay(ui.painter(), spread_rect, &paper, anim_state);

        if ui.put(right_btn_rect, egui::Button::new("▶")).clicked() {
            nav_cmd = Some(NotebookCommand::NextSpread);
        }
    }

    if let Some(cmd) = nav_cmd {
        if let Some(vm) = view.active_notebook.as_mut() {
            let _ = vm.dispatch(cmd);
            *view.inline_edit = None;
        }
    }

    NotebookViewResult {
        trigger_close,
        closed_notebook: None,
    }
}
