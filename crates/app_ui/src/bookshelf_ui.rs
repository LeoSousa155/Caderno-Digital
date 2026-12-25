use std::collections::HashMap;
use std::path::PathBuf;

use core_model::{ColorRgba, CoverStyle, NOTEBOOK_FILE_EXTENSION, NotebookId, ShelfTheme};
use core_vm::{LibraryCommand, LibraryViewModel, NotebookSummary, smooth_stroke_points};
use eframe::egui;

use crate::book_renderer::to_egui_color;
use crate::cover_editor::{CoverEditorDraft, NotebookInfoModal};
use crate::i18n::Strings;
use crate::icons::draw_chevron_button;
use crate::pdf_export::sanitize_file_stem;
use crate::textures::{draw_bookshelf_wood_background, shelf_palette};

const CARD_W: f32 = 156.0;
const CARD_H: f32 = 216.0;
const CARD_GAP: f32 = 22.0;
const PLANK_H: f32 = 36.0;
const ROW_GAP: f32 = 24.0;
const SIDE_PAD: f32 = 18.0;

pub fn cover_color(cover: &CoverStyle) -> ColorRgba {
    match cover {
        CoverStyle::SolidColor { color } => *color,
        CoverStyle::CustomDrawing { background, .. } => *background,
        CoverStyle::Image { fallback_color, .. } => *fallback_color,
    }
}

pub struct BookshelfState<'a> {
    pub library: &'a mut LibraryViewModel,
    pub cover_draft: &'a mut CoverEditorDraft,
    pub info_modal: &'a mut Option<NotebookInfoModal>,
    pub cover_textures: &'a mut HashMap<PathBuf, egui::TextureHandle>,
    pub notice: &'a mut Option<(String, bool)>,
    pub shelf_theme: ShelfTheme,
    pub strings: Strings,
}

pub enum BookshelfAction {
    None,
    OpenNotebook {
        id: NotebookId,
        origin_rect: egui::Rect,
    },
}

#[derive(Clone)]
enum ShelfSlot<'a> {
    Notebook(&'a NotebookSummary),
    AddNew,
}

pub fn draw_bookshelf(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &mut BookshelfState<'_>,
    load_cover_texture: &mut impl FnMut(
        &egui::Context,
        &mut HashMap<PathBuf, egui::TextureHandle>,
        &PathBuf,
    ) -> Option<egui::TextureHandle>,
) -> BookshelfAction {
    let pal = shelf_palette(state.shelf_theme);
    draw_bookshelf_wood_background(ui.painter(), ui.max_rect(), state.shelf_theme);

    let is_light_shelf = matches!(state.shelf_theme, ShelfTheme::LightOak);
    let header_bg = if is_light_shelf {
        egui::Color32::from_rgba_unmultiplied(245, 232, 210, 210)
    } else {
        egui::Color32::from_rgba_unmultiplied(24, 18, 14, 185)
    };
    let header_fg = if is_light_shelf {
        egui::Color32::from_rgb(38, 26, 16)
    } else {
        egui::Color32::from_rgb(246, 236, 218)
    };

    // Barra superior da estante com alto contraste garantido em modo claro e escuro
    egui::Frame::NONE
        .fill(header_bg)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_white_alpha(28)))
        .show(ui, |ui| {
            // Força visual legível para botões/menus dentro da barra escura da estante
            if !is_light_shelf {
                let mut v = egui::Visuals::dark();
                v.override_text_color = Some(header_fg);
                *ui.visuals_mut() = v;
            }
            ui.horizontal_wrapped(|ui| {
                ui.heading(
                    egui::RichText::new(state.strings.bookshelf_title())
                        .color(header_fg)
                        .strong(),
                );
                ui.add_space(12.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.library.search_query)
                        .hint_text(state.strings.search_placeholder())
                        .desired_width(210.0),
                );

                // Menu separado de Etiquetas (organizado mesmo com dezenas de etiquetas)
                let tags = state.library.groups();
                let active_tag_label = match &state.library.group_filter {
                    Some(t) => format!("🏷 {t} ▾"),
                    None => format!(
                        "🏷 {} ▾",
                        state.strings.tags_label().trim_end_matches(':')
                    ),
                };
                ui.menu_button(active_tag_label, |ui| {
                    let all_selected = state.library.group_filter.is_none();
                    if ui
                        .selectable_label(all_selected, state.strings.all_label())
                        .clicked()
                    {
                        state.library.group_filter = None;
                        ui.close_menu();
                    }
                    if !tags.is_empty() {
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for tag in &tags {
                                    let selected = state
                                        .library
                                        .group_filter
                                        .as_deref()
                                        .is_some_and(|g| g.eq_ignore_ascii_case(tag));
                                    if ui.selectable_label(selected, tag).clicked() {
                                        state.library.group_filter = if selected {
                                            None
                                        } else {
                                            Some(tag.clone())
                                        };
                                        ui.close_menu();
                                    }
                                }
                            });
                    } else {
                        ui.weak("Sem etiquetas atribuídas");
                    }
                });

                ui.toggle_value(&mut state.library.reorder_mode, state.strings.edit_order());
                ui.separator();
                if ui
                    .button(format!("📥 {}", state.strings.import_notebook()))
                    .on_hover_text("Importar um caderno partilhado (.cdnb ou .json)")
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(state.strings.import_notebook())
                        .add_filter("Caderno Digital", &[NOTEBOOK_FILE_EXTENSION, "json"])
                        .pick_file()
                    {
                        match state.library.import_notebook_from_path(&path) {
                            Ok(id) => {
                                let title = state
                                    .library
                                    .notebook(&id)
                                    .map(|n| n.title.clone())
                                    .unwrap_or_default();
                                *state.notice = Some((
                                    format!("✓ Caderno \"{title}\" importado com sucesso."),
                                    false,
                                ));
                            }
                            Err(err) => {
                                *state.notice =
                                    Some((format!("✗ Falha ao importar: {err:?}"), true));
                            }
                        }
                    }
                }
            });
        });

    if let Some((msg, is_error)) = state.notice.as_ref() {
        ui.add_space(4.0);
        let color = if *is_error {
            egui::Color32::from_rgb(255, 130, 130)
        } else {
            egui::Color32::from_rgb(115, 230, 145)
        };
        ui.colored_label(color, msg);
    }

    ui.add_space(16.0);

    let summaries = state.library.filtered_summaries();
    let mut pending_open: Option<(NotebookId, egui::Rect)> = None;
    let mut pending_cmd: Option<LibraryCommand> = None;
    let mut pending_edit: Option<NotebookSummary> = None;
    let mut pending_info: Option<NotebookSummary> = None;
    let mut pending_export: Option<NotebookSummary> = None;

    let mut loaded_textures: HashMap<PathBuf, egui::TextureHandle> = HashMap::new();
    for s in &summaries {
        if let CoverStyle::Image { path, .. } = &s.cover {
            if let Some(tex) = load_cover_texture(ctx, state.cover_textures, path) {
                loaded_textures.insert(path.clone(), tex);
            }
        }
    }

    let mut slots: Vec<ShelfSlot<'_>> = summaries.iter().map(ShelfSlot::Notebook).collect();
    slots.push(ShelfSlot::AddNew);

    let avail_w = ui.available_width().max(CARD_W + SIDE_PAD * 2.0);
    let cols = (((avail_w - SIDE_PAD * 2.0 + CARD_GAP) / (CARD_W + CARD_GAP)).floor() as usize)
        .max(1);
    let row_h = CARD_H + PLANK_H + ROW_GAP;
    let num_rows = (slots.len() + cols - 1) / cols;
    let total_h = num_rows as f32 * row_h + 16.0;

    // Coordenadas explícitas para cada linha garantem que os cadernos NUNCA se sobrepõem.
    egui::ScrollArea::vertical().show(ui, |ui| {
        let (canvas_rect, _) = ui.allocate_exact_size(
            egui::vec2(avail_w, total_h),
            egui::Sense::hover(),
        );

        for row_idx in 0..num_rows {
            let row_start = row_idx * cols;
            let row_end = (row_start + cols).min(slots.len());
            let row_slice = &slots[row_start..row_end];
            let row_top = canvas_rect.top() + row_idx as f32 * row_h;

            // Tábua de suporte da estante alinhada exatamente por baixo das capas e por trás dos nomes
            let plank_top = row_top + CARD_H;
            let plank_rect = egui::Rect::from_min_max(
                egui::pos2(canvas_rect.left(), plank_top),
                egui::pos2(canvas_rect.right(), plank_top + PLANK_H),
            );
            let shadow_rect = egui::Rect::from_min_max(
                egui::pos2(canvas_rect.left(), plank_rect.bottom()),
                egui::pos2(canvas_rect.right(), plank_rect.bottom() + 10.0),
            );
            ui.painter().rect_filled(plank_rect, 2.0, pal.plank_fill);
            ui.painter().line_segment(
                [
                    egui::pos2(plank_rect.left(), plank_rect.top()),
                    egui::pos2(plank_rect.right(), plank_rect.top()),
                ],
                egui::Stroke::new(2.0, pal.plank_top_highlight),
            );
            ui.painter().line_segment(
                [
                    egui::pos2(plank_rect.left(), plank_rect.bottom()),
                    egui::pos2(plank_rect.right(), plank_rect.bottom()),
                ],
                egui::Stroke::new(1.5, pal.plank_bottom_edge),
            );
            ui.painter()
                .rect_filled(shadow_rect, 0.0, egui::Color32::from_black_alpha(70));

            for (col_idx, slot) in row_slice.iter().enumerate() {
                let x = canvas_rect.left() + SIDE_PAD + col_idx as f32 * (CARD_W + CARD_GAP);
                let cover_rect = egui::Rect::from_min_size(
                    egui::pos2(x, row_top),
                    egui::vec2(CARD_W, CARD_H),
                );
                let title_rect = egui::Rect::from_min_size(
                    egui::pos2(x, plank_top + 5.0),
                    egui::vec2(CARD_W, PLANK_H - 10.0),
                );

                match slot {
                    ShelfSlot::Notebook(summary) => {
                        draw_bookshelf_card(
                            ui,
                            summary,
                            cover_rect,
                            title_rect,
                            pal.title_color,
                            state.library.reorder_mode,
                            &loaded_textures,
                            &mut pending_open,
                            &mut pending_cmd,
                            &mut pending_edit,
                            &mut pending_info,
                            &mut pending_export,
                        );
                    }
                    ShelfSlot::AddNew => {
                        let plus_resp = ui.interact(
                            cover_rect,
                            ui.id().with("add_new_notebook_card"),
                            egui::Sense::click(),
                        );
                        let stroke_col = if plus_resp.hovered() {
                            egui::Color32::from_rgb(245, 214, 148)
                        } else {
                            pal.title_color.linear_multiply(0.85)
                        };
                        ui.painter().rect_filled(
                            cover_rect,
                            8.0,
                            egui::Color32::from_rgba_unmultiplied(255, 248, 232, 22),
                        );
                        ui.painter().rect_stroke(
                            cover_rect,
                            8.0,
                            egui::Stroke::new(2.0, stroke_col),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            cover_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "+",
                            egui::FontId::proportional(44.0),
                            stroke_col,
                        );
                        ui.painter().text(
                            title_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            state.strings.new_notebook(),
                            egui::FontId::proportional(13.5),
                            pal.title_color,
                        );
                        if plus_resp.clicked() {
                            let initial_tags = state
                                .library
                                .group_filter
                                .clone()
                                .into_iter()
                                .collect::<Vec<_>>();
                            *state.cover_draft = CoverEditorDraft {
                                open: true,
                                tags: initial_tags,
                                ..Default::default()
                            };
                        }
                    }
                }
            }
        }
    });

    if let Some(summary) = pending_edit {
        *state.cover_draft = CoverEditorDraft::from_summary(&summary);
    }
    if let Some(summary) = pending_info {
        *state.info_modal = Some(NotebookInfoModal {
            open: true,
            id: summary.id,
            title: summary.title,
            tags: summary.tags,
            pattern: summary.paper_pattern,
            page_count: summary.page_count,
            last_edited_page: summary.last_edited_page,
            description: summary.description,
        });
    }
    if let Some(summary) = pending_export {
        let default_name = format!(
            "{}.{}",
            sanitize_file_stem(&summary.title),
            NOTEBOOK_FILE_EXTENSION
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Exportar caderno")
            .add_filter("Caderno Digital", &[NOTEBOOK_FILE_EXTENSION])
            .set_file_name(&default_name)
            .save_file()
        {
            match state.library.export_notebook_to_path(&summary.id, &path) {
                Ok(()) => {
                    *state.notice = Some((
                        format!("✓ Caderno exportado para {}", path.display()),
                        false,
                    ));
                }
                Err(err) => {
                    *state.notice = Some((format!("✗ Falha ao exportar: {err:?}"), true));
                }
            }
        }
    }
    if let Some(cmd) = pending_cmd {
        let _ = state.library.dispatch(cmd);
    }

    if let Some((id, origin_rect)) = pending_open {
        BookshelfAction::OpenNotebook { id, origin_rect }
    } else {
        BookshelfAction::None
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bookshelf_card(
    ui: &mut egui::Ui,
    summary: &NotebookSummary,
    rect: egui::Rect,
    title_rect: egui::Rect,
    title_color: egui::Color32,
    reorder_mode: bool,
    textures: &HashMap<PathBuf, egui::TextureHandle>,
    pending_open: &mut Option<(NotebookId, egui::Rect)>,
    pending_cmd: &mut Option<LibraryCommand>,
    pending_edit: &mut Option<NotebookSummary>,
    pending_info: &mut Option<NotebookSummary>,
    pending_export: &mut Option<NotebookSummary>,
) {
    let cover_col = to_egui_color(cover_color(&summary.cover));
    let response = ui.interact(
        rect,
        ui.id().with(("nb_card", &summary.id.0)),
        egui::Sense::click(),
    );

    // Sombra suave apoiada sobre a tábua da estante
    ui.painter().rect_filled(
        rect.translate(egui::vec2(4.0, 2.0)),
        8.0,
        egui::Color32::from_black_alpha(95),
    );
    ui.painter().rect_filled(rect, 8.0, cover_col);

    match &summary.cover {
        CoverStyle::Image { path, .. } => {
            if let Some(tex) = textures.get(path) {
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        }
        CoverStyle::CustomDrawing { strokes, .. } => {
            for stroke in strokes {
                let pts: Vec<egui::Pos2> = smooth_stroke_points(&stroke.points, 4)
                    .into_iter()
                    .map(|(px, py)| egui::pos2(rect.left() + px, rect.top() + py))
                    .collect();
                if pts.len() >= 2 {
                    ui.painter().add(egui::Shape::line(
                        pts,
                        egui::Stroke::new(stroke.width, to_egui_color(stroke.color)),
                    ));
                }
            }
        }
        CoverStyle::SolidColor { .. } => {}
    }

    // Lombada lateral esquerda do caderno fechado
    let spine_rect =
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 12.0, rect.bottom()));
    ui.painter()
        .rect_filled(spine_rect, 4.0, egui::Color32::from_black_alpha(55));
    ui.painter().rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(2.0, egui::Color32::from_rgb(30, 24, 20)),
        egui::StrokeKind::Inside,
    );

    // Título truncado desenhado diretamente com o painter (nunca move o cursor do ScrollArea!)
    let draw_clipped_title = |painter: &egui::Painter, box_rect: egui::Rect, text: &str| {
        let clipped = painter.with_clip_rect(box_rect);
        let galley = clipped.layout_no_wrap(
            text.to_string(),
            egui::FontId::proportional(13.5),
            title_color,
        );
        let x = if galley.size().x < box_rect.width() {
            box_rect.center().x - galley.size().x * 0.5
        } else {
            box_rect.left()
        };
        let y = box_rect.center().y - galley.size().y * 0.5;
        clipped.galley(egui::pos2(x, y), galley, title_color);
    };

    if reorder_mode {
        let arrow_size = 24.0;
        let left_arrow_rect = egui::Rect::from_center_size(
            egui::pos2(title_rect.left() + arrow_size * 0.5, title_rect.center().y),
            egui::vec2(arrow_size, arrow_size),
        );
        let right_arrow_rect = egui::Rect::from_center_size(
            egui::pos2(title_rect.right() - arrow_size * 0.5, title_rect.center().y),
            egui::vec2(arrow_size, arrow_size),
        );
        let inner_title_rect = egui::Rect::from_min_max(
            egui::pos2(left_arrow_rect.right() + 4.0, title_rect.top()),
            egui::pos2(right_arrow_rect.left() - 4.0, title_rect.bottom()),
        );
        if draw_chevron_button(
            ui,
            left_arrow_rect,
            ui.id().with(("move_left", &summary.id.0)),
            true,
            true,
            "Mover para a esquerda",
        )
        .clicked()
        {
            *pending_cmd = Some(LibraryCommand::MoveNotebook {
                id: summary.id.clone(),
                delta: -1,
            });
        }
        draw_clipped_title(ui.painter(), inner_title_rect, &summary.title);
        if draw_chevron_button(
            ui,
            right_arrow_rect,
            ui.id().with(("move_right", &summary.id.0)),
            false,
            true,
            "Mover para a direita",
        )
        .clicked()
        {
            *pending_cmd = Some(LibraryCommand::MoveNotebook {
                id: summary.id.clone(),
                delta: 1,
            });
        }
    } else {
        draw_clipped_title(ui.painter(), title_rect, &summary.title);
    }

    // Botão de menu (⋮) discreto e legível no canto superior direito da capa
    let menu_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 28.0, rect.top() + 6.0),
        egui::vec2(22.0, 22.0),
    );
    let menu_id = ui.id().with(("card_menu_btn", &summary.id.0));
    // O id do popup tem de ser distinto do id do botão de interação: o egui cria
    // o widget da Area do popup no layer Foreground com esse id, e reutilizar o id
    // do botão (registado no layer Background) rebenta a assertiva de layer_id.
    let menu_popup_id = ui.id().with(("card_menu_popup", &summary.id.0));
    let menu_resp = ui.interact(menu_rect, menu_id, egui::Sense::click());
    let menu_bg = if menu_resp.hovered() {
        egui::Color32::from_rgba_unmultiplied(20, 16, 14, 210)
    } else {
        egui::Color32::from_rgba_unmultiplied(20, 16, 14, 130)
    };
    ui.painter().circle_filled(menu_rect.center(), 11.0, menu_bg);
    for dy in [-4.5f32, 0.0, 4.5] {
        ui.painter().circle_filled(
            menu_rect.center() + egui::vec2(0.0, dy),
            1.4,
            egui::Color32::from_rgb(248, 240, 228),
        );
    }
    let mut opened_menu = false;
    menu_resp.context_menu(|ui| {
        opened_menu = true;
        if ui.button("ℹ Info").clicked() {
            *pending_info = Some(summary.clone());
            ui.close_menu();
        }
        if ui.button("✏ Editar Nome, Etiquetas e Capa").clicked() {
            *pending_edit = Some(summary.clone());
            ui.close_menu();
        }
        if ui.button("📤 Exportar Caderno...").clicked() {
            *pending_export = Some(summary.clone());
            ui.close_menu();
        }
        if ui.button("🗑 Deletar").clicked() {
            *pending_cmd = Some(LibraryCommand::DeleteNotebook {
                id: summary.id.clone(),
            });
            ui.close_menu();
        }
    });
    if menu_resp.clicked() {
        opened_menu = true;
        ui.memory_mut(|m| m.open_popup(menu_popup_id));
    }
    egui::popup::popup_below_widget(
        ui,
        menu_popup_id,
        &menu_resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(180.0);
            if ui.button("ℹ Info").clicked() {
                *pending_info = Some(summary.clone());
                ui.memory_mut(|m| m.close_popup());
            }
            if ui.button("✏ Editar Nome, Etiquetas e Capa").clicked() {
                *pending_edit = Some(summary.clone());
                ui.memory_mut(|m| m.close_popup());
            }
            if ui.button("📤 Exportar Caderno...").clicked() {
                *pending_export = Some(summary.clone());
                ui.memory_mut(|m| m.close_popup());
            }
            if ui.button("🗑 Deletar").clicked() {
                *pending_cmd = Some(LibraryCommand::DeleteNotebook {
                    id: summary.id.clone(),
                });
                ui.memory_mut(|m| m.close_popup());
            }
        },
    );

    if response.clicked() && !opened_menu && !reorder_mode {
        *pending_open = Some((summary.id.clone(), rect));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use core_model::{ColorRgba, InMemoryNotebookStore, PaperPattern};

    #[test]
    fn card_menu_popup_does_not_reuse_button_widget_id() {
        let mut library = LibraryViewModel::new(Arc::new(InMemoryNotebookStore::default()))
            .expect("in-memory library");
        library
            .dispatch(LibraryCommand::CreateNotebook {
                title: "Caderno de teste".into(),
                group: None,
                tags: Vec::new(),
                cover: CoverStyle::SolidColor {
                    color: ColorRgba::rgb(10, 20, 30),
                },
                paper_pattern: PaperPattern::Ruled,
                paper_age: 0.1,
            })
            .expect("create notebook");
        let summary = library.summaries()[0].clone();

        let ctx = egui::Context::default();
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        };

        let textures = HashMap::new();
        let mut pending_open = None;
        let mut pending_cmd = None;
        let mut pending_edit = None;
        let mut pending_info = None;
        let mut pending_export = None;

        // Antes da correção, abrir o popup com o mesmo id do botão rebentava a
        // assertiva do egui ("changed layer_id during the frame").
        let output = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let popup_id = ui.id().with(("card_menu_popup", &summary.id.0));
                ui.memory_mut(|m| m.open_popup(popup_id));
                draw_bookshelf_card(
                    ui,
                    &summary,
                    egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(CARD_W, CARD_H),
                    ),
                    egui::Rect::from_min_size(
                        egui::pos2(0.0, CARD_H + 5.0),
                        egui::vec2(CARD_W, PLANK_H - 10.0),
                    ),
                    egui::Color32::WHITE,
                    false,
                    &textures,
                    &mut pending_open,
                    &mut pending_cmd,
                    &mut pending_edit,
                    &mut pending_info,
                    &mut pending_export,
                );
            });
        });

        assert!(pending_open.is_none());
        assert!(pending_edit.is_none());
        assert!(!output.shapes.is_empty());
    }
}
