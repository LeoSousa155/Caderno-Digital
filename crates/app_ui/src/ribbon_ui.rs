use core_model::{ColorRgba, PageNumber, TextBlockId};
use core_vm::{EraserMode, NotebookCommand, NotebookViewModel, ShapeKind, ToolKind};
use eframe::egui;

use crate::book_renderer::to_egui_color;
use crate::cover_editor::{pattern_label, ALL_PAPER_PATTERNS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonTab {
    Write,
    Selection,
    PaperVisual,
    Navigation,
}

pub struct RibbonState<'a> {
    pub active_tab: &'a mut RibbonTab,
    pub pen_color: &'a mut ColorRgba,
    pub pen_width: &'a mut f32,
    pub eraser_radius: &'a mut f32,
    pub eraser_mode: &'a mut EraserMode,
    pub shape_kind: &'a mut ShapeKind,
    pub system_fonts: &'a [String],
    pub selected_font: &'a mut String,
    pub selected_text_size: &'a mut f32,
    pub text_bold: &'a mut bool,
    pub text_underline: &'a mut bool,
    pub text_strikethrough: &'a mut bool,
    pub page_jump_input: &'a mut String,
    pub last_focused_page: Option<PageNumber>,
    pub active_inline_edit: Option<(PageNumber, TextBlockId)>,
}

pub fn build_text_tool(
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

pub fn draw_tabbed_ribbon(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    state: &mut RibbonState<'_>,
) -> bool {
    let mut trigger_close = false;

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

        ui.selectable_value(state.active_tab, RibbonTab::Write, "✏ Escrita");
        ui.selectable_value(state.active_tab, RibbonTab::Selection, "⬚ Seleção");
        ui.selectable_value(
            state.active_tab,
            RibbonTab::PaperVisual,
            "📄 Papel & Visual",
        );
        ui.selectable_value(state.active_tab, RibbonTab::Navigation, "📖 Páginas");
    });

    egui::Frame::group(ui.style()).show(ui, |ui| match *state.active_tab {
        RibbonTab::Write => draw_write_tab(ui, vm, state),
        RibbonTab::Selection => draw_selection_tab(ui, vm, state),
        RibbonTab::PaperVisual => draw_paper_tab(ui, vm),
        RibbonTab::Navigation => draw_navigation_tab(ui, vm, state),
    });

    trigger_close
}

fn draw_color_palette(ui: &mut egui::Ui, vm: &mut NotebookViewModel, pen_color: &mut ColorRgba) -> bool {
    let mut changed = false;
    let mut rgb = [pen_color.r, pen_color.g, pen_color.b];
    if ui.color_edit_button_srgb(&mut rgb).changed() {
        *pen_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
        changed = true;
    }
    if ui
        .button("★")
        .on_hover_text("Adicionar cor aos favoritos")
        .clicked()
    {
        let _ = vm.dispatch(NotebookCommand::AddFavoriteColor(*pen_color));
    }

    let favs = vm.favorite_colors().to_vec();
    for fav in favs {
        let (swatch_rect, swatch_resp) =
            ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
        ui.painter()
            .circle_filled(swatch_rect.center(), 8.0, to_egui_color(fav));
        if fav == *pen_color {
            ui.painter().circle_stroke(
                swatch_rect.center(),
                9.5,
                egui::Stroke::new(1.5, egui::Color32::WHITE),
            );
        }
        if swatch_resp.clicked() {
            *pen_color = fav;
            changed = true;
        }
        if swatch_resp.secondary_clicked() {
            let _ = vm.dispatch(NotebookCommand::RemoveFavoriteColor(fav));
        }
    }
    changed
}

fn draw_write_tab(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    state: &mut RibbonState<'_>,
) {
    ui.horizontal_wrapped(|ui| {
        let is_pen = matches!(vm.active_tool(), ToolKind::Pen { .. });
        let is_eraser = matches!(vm.active_tool(), ToolKind::Eraser { .. });
        let is_text = matches!(vm.active_tool(), ToolKind::Text { .. });
        let is_shape = matches!(vm.active_tool(), ToolKind::Shape { .. });

        if ui
            .selectable_label(is_pen, "✏")
            .on_hover_text("Caneta (C)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                color: *state.pen_color,
                width: *state.pen_width,
            }));
        }
        if ui
            .selectable_label(is_eraser, "🧹")
            .on_hover_text("Borracha (B)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
                radius: *state.eraser_radius,
                mode: *state.eraser_mode,
            }));
        }
        if ui
            .selectable_label(is_text, "🔤")
            .on_hover_text("Texto (T)")
            .clicked()
        {
            let tool = build_text_tool(
                *state.selected_text_size,
                *state.pen_color,
                state.selected_font,
                *state.text_bold,
                *state.text_underline,
                *state.text_strikethrough,
            );
            let _ = vm.dispatch(NotebookCommand::SelectTool(tool));
        }
        if ui
            .selectable_label(is_shape, "📐")
            .on_hover_text("Formas Geométricas (F)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Shape {
                kind: *state.shape_kind,
                color: *state.pen_color,
                width: *state.pen_width,
            }));
        }

        ui.separator();

        if is_pen {
            if ui
                .add(egui::Slider::new(state.pen_width, 1.0..=8.0).text("Espessura"))
                .changed()
            {
                let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                    color: *state.pen_color,
                    width: *state.pen_width,
                }));
            }
            ui.separator();
            if draw_color_palette(ui, vm, state.pen_color) {
                let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Pen {
                    color: *state.pen_color,
                    width: *state.pen_width,
                }));
            }
        } else if is_eraser {
            let mut changed = false;
            if ui
                .add(
                    egui::Slider::new(state.eraser_radius, 6.0..=36.0)
                        .text("Tamanho"),
                )
                .changed()
            {
                changed = true;
            }
            ui.separator();
            ui.label("Modo:");
            if ui
                .selectable_value(state.eraser_mode, EraserMode::WholeStroke, "Apagar traço")
                .changed()
            {
                changed = true;
            }
            if ui
                .selectable_value(state.eraser_mode, EraserMode::Area, "Apagar área")
                .changed()
            {
                changed = true;
            }
            if changed {
                let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Eraser {
                    radius: *state.eraser_radius,
                    mode: *state.eraser_mode,
                }));
            }
        } else if is_shape {
            let mut changed = false;
            for (kind, label) in [
                (ShapeKind::Line, "╱ Linha"),
                (ShapeKind::Rectangle, "▭ Retângulo"),
                (ShapeKind::Circle, "◯ Círculo"),
                (ShapeKind::Arrow, "➡ Seta"),
            ] {
                if ui.selectable_value(state.shape_kind, kind, label).changed() {
                    changed = true;
                }
            }
            ui.separator();
            if ui
                .add(egui::Slider::new(state.pen_width, 1.0..=8.0).text("Espessura"))
                .changed()
            {
                changed = true;
            }
            if draw_color_palette(ui, vm, state.pen_color) {
                changed = true;
            }
            if changed {
                let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Shape {
                    kind: *state.shape_kind,
                    color: *state.pen_color,
                    width: *state.pen_width,
                }));
            }
        } else if is_text {
            let mut changed = false;
            egui::ComboBox::from_id_salt("sys_font_picker")
                .selected_text(state.selected_font.as_str())
                .show_ui(ui, |ui| {
                    for f in state.system_fonts {
                        if ui
                            .selectable_value(state.selected_font, f.clone(), f)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            if ui
                .add(egui::Slider::new(state.selected_text_size, 10.0..=36.0).text("Tam."))
                .changed()
            {
                changed = true;
            }
            let mut rgb = [state.pen_color.r, state.pen_color.g, state.pen_color.b];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                *state.pen_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                changed = true;
            }
            if ui
                .toggle_value(state.text_bold, egui::RichText::new("B").strong())
                .on_hover_text("Negrito")
                .changed()
            {
                changed = true;
            }
            if ui
                .toggle_value(
                    state.text_underline,
                    egui::RichText::new("U").underline(),
                )
                .on_hover_text("Sublinhado")
                .changed()
            {
                changed = true;
            }
            if ui
                .toggle_value(
                    state.text_strikethrough,
                    egui::RichText::new("S").strikethrough(),
                )
                .on_hover_text("Riscado")
                .changed()
            {
                changed = true;
            }
            if changed {
                let tool = build_text_tool(
                    *state.selected_text_size,
                    *state.pen_color,
                    state.selected_font,
                    *state.text_bold,
                    *state.text_underline,
                    *state.text_strikethrough,
                );
                let _ = vm.dispatch(NotebookCommand::SelectTool(tool));

                // Atualiza em tempo real o bloco de texto selecionado ou em edição
                if let Some((edit_page, edit_id)) = state.active_inline_edit {
                    let _ = vm.dispatch(NotebookCommand::UpdateTextBoxStyle {
                        page: edit_page,
                        id: edit_id,
                        font_size: *state.selected_text_size,
                        font_family: Some(state.selected_font.clone()),
                        bold: *state.text_bold,
                        underline: *state.text_underline,
                        strikethrough: *state.text_strikethrough,
                        color: *state.pen_color,
                    });
                } else if let Some(page) = vm.selection().page {
                    let sel_texts = vm.selection().texts.clone();
                    for tid in sel_texts {
                        let _ = vm.dispatch(NotebookCommand::UpdateTextBoxStyle {
                            page,
                            id: tid,
                            font_size: *state.selected_text_size,
                            font_family: Some(state.selected_font.clone()),
                            bold: *state.text_bold,
                            underline: *state.text_underline,
                            strikethrough: *state.text_strikethrough,
                            color: *state.pen_color,
                        });
                    }
                }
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

fn draw_selection_tab(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    state: &RibbonState<'_>,
) {
    ui.horizontal_wrapped(|ui| {
        let is_rect = matches!(vm.active_tool(), ToolKind::RectSelect);
        let is_lasso = matches!(vm.active_tool(), ToolKind::LassoSelect);
        let is_move = matches!(vm.active_tool(), ToolKind::Move);
        if ui
            .selectable_label(is_rect, "▭ Retângulo")
            .on_hover_text("Seleção por Retângulo (S)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::RectSelect));
        }
        if ui
            .selectable_label(is_lasso, "〰 Laço")
            .on_hover_text("Seleção por Laço (L)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::LassoSelect));
        }
        if ui
            .selectable_label(is_move, "✋ Mover")
            .on_hover_text("Mover elementos selecionados (M)")
            .clicked()
        {
            let _ = vm.dispatch(NotebookCommand::SelectTool(ToolKind::Move));
        }
        ui.separator();
        if ui.button("Selecionar Tudo (Ctrl+A)").clicked() {
            let target = state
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

fn draw_paper_tab(ui: &mut egui::Ui, vm: &mut NotebookViewModel) {
    ui.horizontal_wrapped(|ui| {
        let mut pat = vm.notebook().paper_style.pattern;
        ui.label("Papel:");
        egui::ComboBox::from_id_salt("open_nb_pattern")
            .selected_text(pattern_label(pat))
            .show_ui(ui, |ui| {
                for option in ALL_PAPER_PATTERNS {
                    if ui
                        .selectable_value(&mut pat, option, pattern_label(option))
                        .changed()
                    {
                        let _ = vm.dispatch(NotebookCommand::SetPaperPattern(pat));
                    }
                }
            });

        let mut spacing = vm.notebook().paper_style.line_spacing;
        if ui
            .add(egui::Slider::new(&mut spacing, 14.0..=44.0).text("Espaço"))
            .changed()
        {
            let _ = vm.dispatch(NotebookCommand::SetPaperLineSpacing(spacing));
        }

        let mut has_margin = vm.notebook().paper_style.margin_color.is_some();
        if ui.checkbox(&mut has_margin, "Margem").changed() {
            let _ = vm.dispatch(NotebookCommand::SetPaperMarginEnabled(has_margin));
        }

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
            .add(egui::Slider::new(&mut noise, 0.0..=1.0).text("Fibras"))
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
            .checkbox(&mut turn_anim, "Animar viragem")
            .changed()
        {
            let _ = vm.dispatch(NotebookCommand::SetPageTurnAnimation(turn_anim));
        }
    });
}

fn draw_navigation_tab(
    ui: &mut egui::Ui,
    vm: &mut NotebookViewModel,
    state: &mut RibbonState<'_>,
) {
    ui.horizontal_wrapped(|ui| {
        let (left_num, right_num) = vm.active_spread();
        ui.label(format!("Páginas {} – {}", left_num.get(), right_num.get()));
        ui.separator();
        ui.label("Ir para página:");
        ui.add(egui::TextEdit::singleline(state.page_jump_input).desired_width(44.0));
        if ui.button("Ir").clicked() {
            if let Ok(n) = state.page_jump_input.trim().parse::<usize>() {
                if let Some(p) = PageNumber::new(n) {
                    let _ = vm.dispatch(NotebookCommand::JumpToPage(p));
                }
            }
        }
    });
}
