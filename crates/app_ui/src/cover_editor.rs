use std::path::PathBuf;

use core_model::{
    ColorRgba, CoverStyle, MAX_NOTEBOOK_TITLE_LEN, NotebookId, PageNumber, PaperPattern, Stroke,
    StrokeId, StrokePoint, clamp_notebook_title, normalize_tags,
};
use core_vm::{smooth_stroke_points, LibraryCommand, LibraryViewModel, NotebookSummary};
use eframe::egui;

use crate::book_renderer::to_egui_color;

pub const ALL_PAPER_PATTERNS: [PaperPattern; 7] = [
    PaperPattern::Ruled,
    PaperPattern::Grid,
    PaperPattern::DotGrid,
    PaperPattern::MusicStaff,
    PaperPattern::Isometric,
    PaperPattern::Cornell,
    PaperPattern::Blank,
];

pub fn pattern_label(pattern: PaperPattern) -> &'static str {
    match pattern {
        PaperPattern::Ruled => "Pautado",
        PaperPattern::Grid => "Quadriculado",
        PaperPattern::DotGrid => "Pontilhado",
        PaperPattern::MusicStaff => "Partitura (Musical)",
        PaperPattern::Isometric => "Isométrico",
        PaperPattern::Cornell => "Método Cornell",
        PaperPattern::Blank => "Em branco",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverKindChoice {
    Solid,
    Drawing,
    Image,
}

pub struct CoverEditorDraft {
    pub open: bool,
    pub editing_id: Option<NotebookId>,
    pub title: String,
    pub tags: Vec<String>,
    pub new_tag_input: String,
    pub kind: CoverKindChoice,
    pub base_color: [u8; 3],
    pub drawing_strokes: Vec<Stroke>,
    pub active_cover_stroke: Option<Vec<StrokePoint>>,
    pub drawing_pen_color: [u8; 3],
    pub image_path: String,
    pub paper_pattern: PaperPattern,
    pub paper_age: f32,
    pub next_stroke_id: u64,
}

impl Default for CoverEditorDraft {
    fn default() -> Self {
        Self {
            open: false,
            editing_id: None,
            title: "Novo Caderno".to_string(),
            tags: Vec::new(),
            new_tag_input: String::new(),
            kind: CoverKindChoice::Solid,
            base_color: [46, 86, 122],
            drawing_strokes: Vec::new(),
            active_cover_stroke: None,
            drawing_pen_color: [245, 232, 199],
            image_path: String::new(),
            paper_pattern: PaperPattern::Ruled,
            paper_age: 0.45,
            next_stroke_id: 1,
        }
    }
}

impl CoverEditorDraft {
    pub fn from_summary(summary: &NotebookSummary) -> Self {
        let mut draft = Self {
            open: true,
            editing_id: Some(summary.id.clone()),
            title: summary.title.clone(),
            tags: summary.tags.clone(),
            new_tag_input: String::new(),
            paper_pattern: summary.paper_pattern,
            ..Default::default()
        };
        match &summary.cover {
            CoverStyle::SolidColor { color } => {
                draft.kind = CoverKindChoice::Solid;
                draft.base_color = [color.r, color.g, color.b];
            }
            CoverStyle::CustomDrawing {
                background,
                strokes,
            } => {
                draft.kind = CoverKindChoice::Drawing;
                draft.base_color = [background.r, background.g, background.b];
                draft.drawing_strokes = strokes.clone();
                draft.next_stroke_id = strokes.iter().map(|s| s.id.0).max().unwrap_or(0) + 1;
            }
            CoverStyle::Image {
                path,
                fallback_color,
            } => {
                draft.kind = CoverKindChoice::Image;
                draft.base_color = [fallback_color.r, fallback_color.g, fallback_color.b];
                draft.image_path = path.to_string_lossy().to_string();
            }
        }
        draft
    }

    pub fn build_cover_style(&self) -> CoverStyle {
        let [r, g, b] = self.base_color;
        let bg = ColorRgba::rgb(r, g, b);
        match self.kind {
            CoverKindChoice::Solid => CoverStyle::SolidColor { color: bg },
            CoverKindChoice::Drawing => CoverStyle::CustomDrawing {
                background: bg,
                strokes: self.drawing_strokes.clone(),
            },
            CoverKindChoice::Image => CoverStyle::Image {
                path: PathBuf::from(self.image_path.trim()),
                fallback_color: bg,
            },
        }
    }
}

pub struct NotebookInfoModal {
    pub open: bool,
    pub id: NotebookId,
    pub title: String,
    pub tags: Vec<String>,
    pub pattern: PaperPattern,
    pub page_count: usize,
    pub last_edited_page: PageNumber,
    pub description: String,
}

pub fn draw_info_modal(
    ctx: &egui::Context,
    library: &mut LibraryViewModel,
    info_modal: &mut Option<NotebookInfoModal>,
) {
    let Some(mut modal) = info_modal.take() else {
        return;
    };
    let mut open = modal.open;
    let mut save = false;
    let mut close = false;

    egui::Window::new("Informações do Caderno")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.strong(&modal.title);
            ui.separator();
            if !modal.tags.is_empty() {
                ui.label(format!("Etiquetas: {}", modal.tags.join(", ")));
            }
            ui.label(format!("Tipo de marcação: {}", pattern_label(modal.pattern)));
            ui.label(format!("Total de páginas: {}", modal.page_count));
            ui.label(format!("Última página editada: {}", modal.last_edited_page.get()));
            ui.add_space(6.0);
            ui.label("Descrição:");
            ui.add(
                egui::TextEdit::multiline(&mut modal.description)
                    .desired_rows(3)
                    .desired_width(280.0),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Guardar").clicked() {
                    save = true;
                }
                if ui.button("Fechar").clicked() {
                    close = true;
                }
            });
        });

    if save {
        let _ = library.dispatch(LibraryCommand::UpdateNotebookInfo {
            id: modal.id,
            description: modal.description,
        });
    } else if !close && open {
        *info_modal = Some(modal);
    }
}

pub fn draw_cover_editor_modal(
    ctx: &egui::Context,
    library: &mut LibraryViewModel,
    draft: &mut CoverEditorDraft,
) {
    if !draft.open {
        return;
    }

    let is_editing = draft.editing_id.is_some();
    let window_title = if is_editing {
        "Editar Caderno e Capa"
    } else {
        "Criar Novo Caderno"
    };

    let existing_groups = library.groups();
    let mut open = draft.open;
    let mut submit = false;
    let mut cancel = false;

    egui::Window::new(window_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Nome:");
                ui.add(
                    egui::TextEdit::singleline(&mut draft.title)
                        .char_limit(MAX_NOTEBOOK_TITLE_LEN)
                        .desired_width(220.0),
                );
                ui.weak(format!(
                    "{}/{}",
                    draft.title.chars().count(),
                    MAX_NOTEBOOK_TITLE_LEN
                ));
            });

            ui.label("Etiquetas:");
            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut draft.new_tag_input)
                        .hint_text("Ex.: Estudos, Música, Projeto")
                        .desired_width(180.0),
                );
                let add_clicked = ui.button("+ Adicionar").clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if add_clicked {
                    let parts: Vec<String> = draft
                        .new_tag_input
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    draft.tags.extend(parts);
                    draft.tags = normalize_tags(std::mem::take(&mut draft.tags));
                    draft.new_tag_input.clear();
                }
            });
            if !draft.tags.is_empty() {
                let mut to_remove: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Atribuídas:");
                    for (idx, tag) in draft.tags.iter().enumerate() {
                        if ui.small_button(format!("{tag} ×")).clicked() {
                            to_remove = Some(idx);
                        }
                    }
                });
                if let Some(idx) = to_remove {
                    draft.tags.remove(idx);
                }
            }
            if !existing_groups.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Existentes:");
                    for tag in &existing_groups {
                        let active = draft.tags.iter().any(|t| t.eq_ignore_ascii_case(tag));
                        if ui.selectable_label(active, tag).clicked() {
                            if active {
                                draft.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
                            } else {
                                draft.tags.push(tag.clone());
                                draft.tags = normalize_tags(std::mem::take(&mut draft.tags));
                            }
                        }
                    }
                });
            }

            ui.horizontal(|ui| {
                ui.label("Tipo de capa:");
                ui.selectable_value(&mut draft.kind, CoverKindChoice::Solid, "Cor sólida");
                ui.selectable_value(&mut draft.kind, CoverKindChoice::Drawing, "Desenho");
                ui.selectable_value(&mut draft.kind, CoverKindChoice::Image, "Imagem");
            });

            ui.horizontal(|ui| {
                ui.label("Cor base:");
                ui.color_edit_button_srgb(&mut draft.base_color);
            });

            match draft.kind {
                CoverKindChoice::Solid => {}
                CoverKindChoice::Drawing => {
                    ui.horizontal(|ui| {
                        ui.label("Cor do traço:");
                        ui.color_edit_button_srgb(&mut draft.drawing_pen_color);
                        if ui.button("Limpar").clicked() {
                            draft.drawing_strokes.clear();
                        }
                    });
                    let (canvas_rect, _) = ui.allocate_exact_size(
                        egui::vec2(156.0, 216.0),
                        egui::Sense::click_and_drag(),
                    );
                    let painter = ui.painter_at(canvas_rect);
                    let [r, g, b] = draft.base_color;
                    painter.rect_filled(canvas_rect, 8.0, egui::Color32::from_rgb(r, g, b));

                    for stroke in &draft.drawing_strokes {
                        let pts: Vec<egui::Pos2> = smooth_stroke_points(&stroke.points, 4)
                            .into_iter()
                            .map(|(px, py)| {
                                egui::pos2(canvas_rect.left() + px, canvas_rect.top() + py)
                            })
                            .collect();
                        if pts.len() >= 2 {
                            painter.add(egui::Shape::line(
                                pts,
                                egui::Stroke::new(stroke.width, to_egui_color(stroke.color)),
                            ));
                        }
                    }

                    let (pressed, down, released, pos) = ui.input(|i| {
                        (
                            i.pointer.primary_pressed(),
                            i.pointer.primary_down(),
                            i.pointer.primary_released(),
                            i.pointer.latest_pos(),
                        )
                    });
                    if let Some(p) = pos.filter(|p| canvas_rect.contains(*p)) {
                        let local = StrokePoint {
                            x: p.x - canvas_rect.left(),
                            y: p.y - canvas_rect.top(),
                            pressure: 1.0,
                        };
                        if pressed {
                            draft.active_cover_stroke = Some(vec![local]);
                        } else if down {
                            if let Some(pts) = draft.active_cover_stroke.as_mut() {
                                pts.push(local);
                            }
                        }
                    }
                    if let Some(pts) = draft.active_cover_stroke.as_ref() {
                        if pts.len() >= 2 {
                            let [pr, pg, pb] = draft.drawing_pen_color;
                            let screen_pts: Vec<egui::Pos2> = smooth_stroke_points(pts, 4)
                                .into_iter()
                                .map(|(px, py)| {
                                    egui::pos2(canvas_rect.left() + px, canvas_rect.top() + py)
                                })
                                .collect();
                            painter.add(egui::Shape::line(
                                screen_pts,
                                egui::Stroke::new(2.5, egui::Color32::from_rgb(pr, pg, pb)),
                            ));
                        }
                    }
                    if released {
                        if let Some(pts) = draft.active_cover_stroke.take() {
                            if !pts.is_empty() {
                                let [pr, pg, pb] = draft.drawing_pen_color;
                                let id = StrokeId(draft.next_stroke_id);
                                draft.next_stroke_id += 1;
                                draft.drawing_strokes.push(Stroke {
                                    id,
                                    color: ColorRgba::rgb(pr, pg, pb),
                                    width: 2.5,
                                    smooth: true,
                                    is_highlighter: false,
                                    filled: false,
                                    points: pts,
                                });
                            }
                        }
                    }
                }
                CoverKindChoice::Image => {
                    ui.horizontal(|ui| {
                        if ui.button("🖼 Inserir Imagem...").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Imagens", &["png", "jpg", "jpeg"])
                                .pick_file()
                            {
                                draft.image_path = path.to_string_lossy().to_string();
                            }
                        }
                        if !draft.image_path.is_empty() {
                            let name = PathBuf::from(&draft.image_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            ui.label(name);
                        } else {
                            ui.weak("Nenhuma imagem selecionada");
                        }
                    });
                }
            }

            if !is_editing {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Tipo de papel:");
                    egui::ComboBox::from_id_salt("new_nb_pattern")
                        .selected_text(pattern_label(draft.paper_pattern))
                        .show_ui(ui, |ui| {
                            for pat in ALL_PAPER_PATTERNS {
                                ui.selectable_value(
                                    &mut draft.paper_pattern,
                                    pat,
                                    pattern_label(pat),
                                );
                            }
                        });
                });
                ui.add(
                    egui::Slider::new(&mut draft.paper_age, 0.0..=1.0).text("Idade do papel"),
                );
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let btn_label = if is_editing {
                    "Guardar Alterações"
                } else {
                    "Criar Caderno"
                };
                if ui.button(btn_label).clicked() {
                    submit = true;
                }
                if ui.button("Cancelar").clicked() {
                    cancel = true;
                }
            });
        });

    if submit {
        let title = if draft.title.trim().is_empty() {
            "Caderno Sem Título".to_string()
        } else {
            clamp_notebook_title(&draft.title)
        };
        let extra: Vec<String> = draft
            .new_tag_input
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        draft.tags.extend(extra);
        let tags = normalize_tags(std::mem::take(&mut draft.tags));
        let group = tags.first().cloned();
        let cover = draft.build_cover_style();
        if let Some(id) = draft.editing_id.clone() {
            let _ = library.dispatch(LibraryCommand::UpdateNotebookMeta {
                id,
                title,
                group,
                tags,
                cover,
            });
        } else {
            let _ = library.dispatch(LibraryCommand::CreateNotebook {
                title,
                group,
                tags,
                cover,
                paper_pattern: draft.paper_pattern,
                paper_age: draft.paper_age,
            });
        }
        *draft = CoverEditorDraft::default();
    } else if cancel || !open {
        draft.open = false;
    }
}
