use std::collections::HashMap;

use core_model::{ColorRgba, ImageId, PageNumber, PaperStyle, StrokePoint};
use core_vm::{BookAnimationState, NotebookCommand, NotebookViewModel};
use eframe::egui;

use crate::book_renderer::{
    ActiveImageResize, ActiveMoveDrag, ActiveSelectionDrag, ActiveShapeDrag, ActiveTableDividerDrag,
    ActiveTableDrag, ActiveTextTransform, ActiveTransformState, InlineTextEdit, PageContextAction,
    draw_book_backdrop_and_stack, draw_center_fold_shadow, draw_page_in_rect,
    draw_page_turn_overlay, to_egui_color,
};
use crate::bookshelf_ui::cover_color;
use crate::icons::draw_chevron_button;
use crate::ribbon_ui::{PageViewPreference, RibbonState, draw_tabbed_ribbon};
use crate::textures::draw_wooden_desk_background;

pub struct NotebookViewContext<'a> {
    pub active_notebook: &'a mut Option<NotebookViewModel>,
    pub active_stroke: &'a mut Option<(PageNumber, Vec<StrokePoint>)>,
    pub active_shape: &'a mut Option<ActiveShapeDrag>,
    pub active_table: &'a mut Option<ActiveTableDrag>,
    pub active_table_divider: &'a mut Option<ActiveTableDividerDrag>,
    pub active_image_resize: &'a mut Option<ActiveImageResize>,
    pub active_transform: &'a mut Option<ActiveTransformState>,
    pub active_sel_drag: &'a mut Option<ActiveSelectionDrag>,
    pub active_move_drag: &'a mut Option<ActiveMoveDrag>,
    pub active_text_transform: &'a mut Option<ActiveTextTransform>,
    pub inline_edit: &'a mut Option<InlineTextEdit>,
    pub last_focused_page: &'a mut Option<PageNumber>,
    pub single_page_cursor: &'a mut PageNumber,
    pub opening_origin_rect: &'a mut Option<egui::Rect>,
    pub image_textures: &'a mut HashMap<ImageId, egui::TextureHandle>,
    pub dark_mode: bool,
    pub ribbon: RibbonState<'a>,
}

pub struct NotebookViewResult {
    pub trigger_close: bool,
    pub closed_notebook: Option<core_model::Notebook>,
    pub context_action: PageContextAction,
}

fn should_use_single_page(pref: PageViewPreference, avail: egui::Vec2) -> bool {
    match pref {
        PageViewPreference::Single => true,
        PageViewPreference::Double => false,
        PageViewPreference::Auto => {
            avail.x < 980.0 || (avail.y > 1.0 && avail.x / avail.y < 1.25)
        }
    }
}

pub fn draw_notebook_view(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    view: &mut NotebookViewContext<'_>,
    get_paper_texture: &mut impl FnMut(&egui::Context, &PaperStyle, bool) -> egui::TextureHandle,
) -> NotebookViewResult {
    draw_wooden_desk_background(ui.painter(), ui.max_rect(), view.dark_mode);
    let mut context_action = PageContextAction::None;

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
                    context_action,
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
                context_action,
            };
        };
        draw_tabbed_ribbon(ui, vm, &mut view.ribbon)
    };
    ui.add_space(10.0);

    // Se o utilizador mudou de ferramenta, fecha e limpa qualquer caixa de texto em edição.
    if *view.ribbon.tool_switched {
        *view.ribbon.tool_switched = false;
        if let (Some(edit), Some(vm)) = (view.inline_edit.take(), view.active_notebook.as_mut()) {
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

    let avail = ui.available_size();
    let single_page = should_use_single_page(*view.ribbon.view_pref, avail);

    let (left_num, right_num, anim_state, left_page, right_page, paper, cover_col): (
        PageNumber,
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
                context_action,
            };
        };
        let (l, r) = vm.active_spread();
        (
            l,
            r,
            vm.animation(),
            vm.notebook().page(l).cloned(),
            vm.notebook().page(r).cloned(),
            vm.notebook().paper_style.clone(),
            cover_color(&vm.notebook().cover),
        )
    };

    // Garante que o cursor de página única pertence ao par ativo ou existe no caderno.
    if single_page
        && view.single_page_cursor.get() != left_num.get()
        && view.single_page_cursor.get() != right_num.get()
    {
        *view.single_page_cursor = left_num;
    }

    let paper_tex = get_paper_texture(ctx, &paper, view.dark_mode);
    let target_w = (avail.x - 110.0).max(if single_page { 320.0 } else { 460.0 });
    let target_h = (avail.y - 30.0).max(340.0);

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
        let start_rect = view
            .opening_origin_rect
            .unwrap_or_else(|| egui::Rect::from_center_size(center, egui::vec2(156.0, 216.0)));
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
    } else if single_page {
        let active_p_num = *view.single_page_cursor;
        let single_page_data = view
            .active_notebook
            .as_ref()
            .and_then(|vm| vm.notebook().page(active_p_num).cloned());
        let area_rect = ui.available_rect_before_wrap();
        let page_rect =
            egui::Rect::from_center_size(area_rect.center(), egui::vec2(target_w, target_h));
        let btn_size = egui::vec2(38.0, 38.0);
        let left_btn_rect = egui::Rect::from_center_size(
            egui::pos2(page_rect.left() - 28.0, page_rect.center().y),
            btn_size,
        );
        let right_btn_rect = egui::Rect::from_center_size(
            egui::pos2(page_rect.right() + 28.0, page_rect.center().y),
            btn_size,
        );

        let can_prev = active_p_num.get() > 1;
        if draw_chevron_button(
            ui,
            left_btn_rect,
            ui.id().with("nav_prev_single"),
            true,
            can_prev,
            "Página anterior",
        )
        .clicked()
            && can_prev
        {
            if let Some(prev) = PageNumber::new(active_p_num.get() - 1) {
                *view.single_page_cursor = prev;
                nav_cmd = Some(NotebookCommand::JumpToPage(prev));
            }
        }

        draw_book_backdrop_and_stack(ui.painter(), page_rect, cover_col, &paper, view.dark_mode);

        if let (Some(vm), Some(pd)) = (view.active_notebook.as_mut(), single_page_data) {
            let act = draw_page_in_rect(
                ui,
                vm,
                view.active_stroke,
                view.active_shape,
                view.active_table,
                view.active_table_divider,
                view.active_image_resize,
                view.active_transform,
                view.active_sel_drag,
                view.active_move_drag,
                view.active_text_transform,
                view.inline_edit,
                view.last_focused_page,
                Some(&paper_tex),
                view.image_textures,
                pd,
                &paper,
                page_rect,
                true,
                true,
                view.dark_mode,
                view.ribbon.strings,
            );
            if act != PageContextAction::None {
                context_action = act;
            }
        }

        if draw_chevron_button(
            ui,
            right_btn_rect,
            ui.id().with("nav_next_single"),
            false,
            true,
            "Próxima página",
        )
        .clicked()
        {
            if let Some(next) = PageNumber::new(active_p_num.get() + 1) {
                *view.single_page_cursor = next;
                nav_cmd = Some(NotebookCommand::JumpToPage(next));
            }
        }
    } else {
        let unfold_t = ((open_factor - 0.35) / 0.65).clamp(0.0, 1.0);
        let spread_w = target_w * (0.5 + 0.5 * unfold_t);
        let spread_h = target_h;
        let page_w = spread_w * 0.5;

        let area_rect = ui.available_rect_before_wrap();
        let spread_rect =
            egui::Rect::from_center_size(area_rect.center(), egui::vec2(spread_w, spread_h));

        let btn_size = egui::vec2(38.0, 38.0);
        let left_btn_rect = egui::Rect::from_center_size(
            egui::pos2(spread_rect.left() - 28.0, spread_rect.center().y),
            btn_size,
        );
        let right_btn_rect = egui::Rect::from_center_size(
            egui::pos2(spread_rect.right() + 28.0, spread_rect.center().y),
            btn_size,
        );

        let can_prev = left_num.get() > 1;
        if draw_chevron_button(
            ui,
            left_btn_rect,
            ui.id().with("nav_prev_spread"),
            true,
            can_prev,
            "Páginas anteriores",
        )
        .clicked()
            && can_prev
        {
            nav_cmd = Some(NotebookCommand::PreviousSpread);
        }

        draw_book_backdrop_and_stack(ui.painter(), spread_rect, cover_col, &paper, view.dark_mode);

        let left_rect = egui::Rect::from_min_size(spread_rect.min, egui::vec2(page_w, spread_h));
        let right_rect = egui::Rect::from_min_size(
            egui::pos2(spread_rect.left() + page_w, spread_rect.top()),
            egui::vec2(page_w, spread_h),
        );

        if let (Some(vm), Some(lp)) = (view.active_notebook.as_mut(), left_page) {
            let act = draw_page_in_rect(
                ui,
                vm,
                view.active_stroke,
                view.active_shape,
                view.active_table,
                view.active_table_divider,
                view.active_image_resize,
                view.active_transform,
                view.active_sel_drag,
                view.active_move_drag,
                view.active_text_transform,
                view.inline_edit,
                view.last_focused_page,
                Some(&paper_tex),
                view.image_textures,
                lp,
                &paper,
                left_rect,
                true,
                false,
                view.dark_mode,
                view.ribbon.strings,
            );
            if act != PageContextAction::None {
                context_action = act;
            }
        }
        if let (Some(vm), Some(rp)) = (view.active_notebook.as_mut(), right_page) {
            let act = draw_page_in_rect(
                ui,
                vm,
                view.active_stroke,
                view.active_shape,
                view.active_table,
                view.active_table_divider,
                view.active_image_resize,
                view.active_transform,
                view.active_sel_drag,
                view.active_move_drag,
                view.active_text_transform,
                view.inline_edit,
                view.last_focused_page,
                Some(&paper_tex),
                view.image_textures,
                rp,
                &paper,
                right_rect,
                false,
                false,
                view.dark_mode,
                view.ribbon.strings,
            );
            if act != PageContextAction::None {
                context_action = act;
            }
        }

        draw_center_fold_shadow(ui.painter(), spread_rect);
        draw_page_turn_overlay(ui.painter(), spread_rect, &paper, anim_state, view.dark_mode);

        if draw_chevron_button(
            ui,
            right_btn_rect,
            ui.id().with("nav_next_spread"),
            false,
            true,
            "Próximas páginas",
        )
        .clicked()
        {
            nav_cmd = Some(NotebookCommand::NextSpread);
        }
    }

    if let Some(cmd) = nav_cmd {
        if let Some(vm) = view.active_notebook.as_mut() {
            let _ = vm.dispatch(cmd);
            *view.inline_edit = None;
        }
    }

    // Mensagem verde transitória quando o caderno é guardado manualmente.
    if let Some(vm) = view.active_notebook.as_ref() {
        if vm.save_feedback_active() {
            let area = ui.max_rect();
            let toast_rect = egui::Rect::from_center_size(
                egui::pos2(area.center().x, area.bottom() - 42.0),
                egui::vec2(220.0, 38.0),
            );
            ui.painter()
                .rect_filled(toast_rect, 10.0, egui::Color32::from_rgb(32, 118, 64));
            ui.painter().rect_stroke(
                toast_rect,
                10.0,
                egui::Stroke::new(1.5, egui::Color32::from_rgb(105, 215, 135)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                toast_rect.center(),
                egui::Align2::CENTER_CENTER,
                view.ribbon.strings.saved_toast(),
                egui::FontId::proportional(15.0),
                egui::Color32::from_rgb(230, 255, 236),
            );
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    NotebookViewResult {
        trigger_close,
        closed_notebook: None,
        context_action,
    }
}
