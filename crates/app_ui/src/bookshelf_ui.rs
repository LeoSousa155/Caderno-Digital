use std::collections::HashMap;
use std::path::PathBuf;

use core_model::{ColorRgba, CoverStyle, NotebookId};
use core_vm::{smooth_stroke_points, LibraryCommand, LibraryViewModel, NotebookSummary};
use eframe::egui;

use crate::book_renderer::to_egui_color;
use crate::cover_editor::{CoverEditorDraft, NotebookInfoModal};
use crate::textures::draw_bookshelf_wood_background;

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
}

pub enum BookshelfAction {
    None,
    OpenNotebook {
        id: NotebookId,
        origin_rect: egui::Rect,
    },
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
    draw_bookshelf_wood_background(ui.painter(), ui.max_rect());

    ui.horizontal(|ui| {
        ui.heading(
            egui::RichText::new("Estante de Cadernos")
                .color(egui::Color32::from_rgb(245, 234, 214)),
        );
        ui.add_space(16.0);
        ui.label("🔍");
        ui.add(
            egui::TextEdit::singleline(&mut state.library.search_query)
                .hint_text("Pesquisar por nome...")
                .desired_width(220.0),
        );
        ui.toggle_value(&mut state.library.reorder_mode, "↕ Editar Ordem");
    });

    // Barra de filtro por grupos de cadernos (sempre visível para facilitar criação/filtragem)
    let groups = state.library.groups();
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("Grupos:")
                .color(egui::Color32::from_rgb(220, 206, 182)),
        );
        let all_selected = state.library.group_filter.is_none();
        if ui.selectable_label(all_selected, "Todos").clicked() {
            state.library.group_filter = None;
        }
        for grp in &groups {
            let selected = state.library.group_filter.as_deref() == Some(grp.as_str());
            if ui.selectable_label(selected, grp).clicked() {
                state.library.group_filter = if selected { None } else { Some(grp.clone()) };
            }
        }
        if groups.is_empty() {
            ui.weak("(atribua um grupo em ⋮ → Editar Nome, Grupo e Capa)");
        }
    });

    ui.add_space(16.0);

    let summaries = state.library.filtered_summaries();
    let mut pending_open: Option<(NotebookId, egui::Rect)> = None;
    let mut pending_cmd: Option<LibraryCommand> = None;
    let mut pending_edit: Option<NotebookSummary> = None;
    let mut pending_info: Option<NotebookSummary> = None;

    let mut loaded_textures: HashMap<PathBuf, egui::TextureHandle> = HashMap::new();
    for s in &summaries {
        if let CoverStyle::Image { path, .. } = &s.cover {
            if let Some(tex) = load_cover_texture(ctx, state.cover_textures, path) {
                loaded_textures.insert(path.clone(), tex);
            }
        }
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for summary in &summaries {
                draw_bookshelf_card(
                    ui,
                    summary,
                    state.library.reorder_mode,
                    &loaded_textures,
                    &mut pending_open,
                    &mut pending_cmd,
                    &mut pending_edit,
                    &mut pending_info,
                );
                ui.add_space(20.0);
            }

            // Card vazio com sinal + para criar novo caderno
            ui.vertical(|ui| {
                let (plus_rect, plus_resp) =
                    ui.allocate_exact_size(egui::vec2(156.0, 216.0), egui::Sense::click());
                let stroke_col = if plus_resp.hovered() {
                    egui::Color32::from_rgb(245, 214, 148)
                } else {
                    egui::Color32::from_rgb(210, 195, 170)
                };
                ui.painter().rect_filled(
                    plus_rect,
                    8.0,
                    egui::Color32::from_rgba_unmultiplied(255, 248, 232, 18),
                );
                ui.painter().rect_stroke(
                    plus_rect,
                    8.0,
                    egui::Stroke::new(2.0, stroke_col),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    plus_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    egui::FontId::proportional(44.0),
                    stroke_col,
                );
                ui.add_space(6.0);
                let (label_rect, _) =
                    ui.allocate_exact_size(egui::vec2(156.0, 24.0), egui::Sense::hover());
                ui.put(
                    label_rect,
                    egui::Label::new(
                        egui::RichText::new("Novo Caderno")
                            .color(egui::Color32::from_rgb(235, 224, 204)),
                    )
                    .truncate(),
                );
                if plus_resp.clicked() {
                    let default_group = state.library.group_filter.clone().unwrap_or_default();
                    *state.cover_draft = CoverEditorDraft {
                        open: true,
                        group: default_group,
                        ..Default::default()
                    };
                }
            });
        });
    });

    if let Some(summary) = pending_edit {
        *state.cover_draft = CoverEditorDraft::from_summary(&summary);
    }
    if let Some(summary) = pending_info {
        *state.info_modal = Some(NotebookInfoModal {
            open: true,
            id: summary.id,
            title: summary.title,
            group: summary.group,
            pattern: summary.paper_pattern,
            page_count: summary.page_count,
            last_edited_page: summary.last_edited_page,
            description: summary.description,
        });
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
    reorder_mode: bool,
    textures: &HashMap<PathBuf, egui::TextureHandle>,
    pending_open: &mut Option<(NotebookId, egui::Rect)>,
    pending_cmd: &mut Option<LibraryCommand>,
    pending_edit: &mut Option<NotebookSummary>,
    pending_info: &mut Option<NotebookSummary>,
) {
    let cover_col = to_egui_color(cover_color(&summary.cover));

    ui.vertical(|ui| {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(156.0, 216.0), egui::Sense::click());

        // Sombra na prateleira
        ui.painter().rect_filled(
            rect.translate(egui::vec2(4.0, 5.0)),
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

        // Nome do caderno sempre por baixo da capa (alocado ANTES de qualquer allocate_new_ui!)
        ui.add_space(6.0);
        let (title_rect, _) =
            ui.allocate_exact_size(egui::vec2(156.0, 24.0), egui::Sense::hover());
        ui.put(
            title_rect,
            egui::Label::new(
                egui::RichText::new(&summary.title)
                    .strong()
                    .color(egui::Color32::from_rgb(245, 234, 214)),
            )
            .truncate(),
        );

        if let Some(grp) = &summary.group {
            let (grp_rect, _) =
                ui.allocate_exact_size(egui::vec2(156.0, 16.0), egui::Sense::hover());
            ui.put(
                grp_rect,
                egui::Label::new(
                    egui::RichText::new(format!("📁 {grp}"))
                        .small()
                        .color(egui::Color32::from_rgb(205, 190, 166)),
                )
                .truncate(),
            );
        }

        // Botão de 3 pontos verticais (⋮) no canto superior direito (desenhado por último para não deslocar o cursor do título)
        let menu_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 28.0, rect.top() + 6.0),
            egui::vec2(22.0, 22.0),
        );
        let mut opened_menu = false;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(menu_rect), |ui| {
            ui.menu_button("⋮", |ui| {
                opened_menu = true;
                if ui.button("ℹ Info").clicked() {
                    *pending_info = Some(summary.clone());
                    ui.close_menu();
                }
                if ui.button("✏ Editar Nome, Grupo e Capa").clicked() {
                    *pending_edit = Some(summary.clone());
                    ui.close_menu();
                }
                if ui.button("🗑 Deletar").clicked() {
                    *pending_cmd = Some(LibraryCommand::DeleteNotebook {
                        id: summary.id.clone(),
                    });
                    ui.close_menu();
                }
            });
        });

        if response.clicked() && !opened_menu && !reorder_mode {
            *pending_open = Some((summary.id.clone(), rect));
        }

        if reorder_mode {
            ui.horizontal(|ui| {
                if ui.button("◀").clicked() {
                    *pending_cmd = Some(LibraryCommand::MoveNotebook {
                        id: summary.id.clone(),
                        delta: -1,
                    });
                }
                ui.label("Mover");
                if ui.button("▶").clicked() {
                    *pending_cmd = Some(LibraryCommand::MoveNotebook {
                        id: summary.id.clone(),
                        delta: 1,
                    });
                }
            });
        }
    });
}
