use std::fs;
use std::io::Write;
use std::path::Path;

use core_model::{
    Notebook, Page, PageNumber, PaperStyle, Stroke, TextBlock, PAGE_LOGICAL_HEIGHT,
    PAGE_LOGICAL_WIDTH,
};
use core_vm::{is_arrow_stroke, smooth_stroke_points};
use eframe::egui;
use flate2::Compression;
use flate2::write::ZlibEncoder;

/// Fator de conversão das coordenadas lógicas (96 DPI) para pontos PDF (72 DPI).
const PDF_LOGICAL_TO_POINTS: f32 = 0.75;
/// Dimensões da folha PDF, proporcionais às dimensões lógicas fixas da página.
const PAGE_W: f32 = PAGE_LOGICAL_WIDTH * PDF_LOGICAL_TO_POINTS;
const PAGE_H: f32 = PAGE_LOGICAL_HEIGHT * PDF_LOGICAL_TO_POINTS;

const FONT_RESOURCES: [(&str, &str); 6] = [
    ("F1", "Helvetica"),
    ("F2", "Helvetica-Bold"),
    ("F3", "Times-Roman"),
    ("F4", "Times-Bold"),
    ("F5", "Courier"),
    ("F6", "Courier-Bold"),
];

struct PdfDoc {
    objects: Vec<Option<Vec<u8>>>,
}

impl PdfDoc {
    fn new() -> Self {
        Self {
            objects: Vec::new(),
        }
    }

    /// Reserva um número de objeto (1-indexed) para preencher mais tarde.
    fn reserve(&mut self) -> usize {
        self.objects.push(None);
        self.objects.len()
    }

    fn add(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(Some(body));
        self.objects.len()
    }

    fn set(&mut self, id: usize, body: Vec<u8>) {
        self.objects[id - 1] = Some(body);
    }

    fn build(self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets = vec![0usize; self.objects.len() + 1];
        for (idx, obj) in self.objects.iter().enumerate() {
            let id = idx + 1;
            offsets[id] = out.len();
            let body = obj.as_deref().unwrap_or(b"null");
            out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_pos = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", self.objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for id in 1..=self.objects.len() {
            out.extend_from_slice(format!("{:010} 00000 n \n", offsets[id]).as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                self.objects.len() + 1,
                xref_pos
            )
            .as_bytes(),
        );
        out
    }
}

fn fmt(v: f32) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-4 {
        format!("{}", rounded.round() as i64)
    } else {
        format!("{rounded:.2}")
    }
}

fn pdf_color(c: core_model::ColorRgba) -> String {
    format!(
        "{} {} {}",
        fmt(c.r as f32 / 255.0),
        fmt(c.g as f32 / 255.0),
        fmt(c.b as f32 / 255.0)
    )
}

fn pdf_y(y: f32) -> f32 {
    PAGE_LOGICAL_HEIGHT - y
}

/// Converte texto UTF-8 para uma string literal PDF em WinAnsi/Latin-1.
fn pdf_text_literal(text: &str) -> String {
    let mut out = String::from("(");
    for ch in text.chars() {
        let byte: u8 = match ch {
            '\t' => b' ',
            c if (' '..='~').contains(&c) => c as u8,
            c if (c as u32) <= 0xFF && (c as u32) >= 0xA0 => c as u32 as u8,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201C}' => 0x93,
            '\u{201D}' => 0x94,
            '\u{2026}' => 0x85,
            '\u{20AC}' => 0x80,
            _ => b'?',
        };
        match byte {
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7E => out.push(byte as char),
            _ => out.push_str(&format!("\\{byte:03o}")),
        }
    }
    out.push(')');
    out
}

fn font_resource(text_block: &TextBlock) -> (&'static str, f32, bool) {
    let family = text_block
        .font_family
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let (serif, mono) = (
        family.contains("georgia")
            || family.contains("times")
            || family.contains("serif")
            || family.contains("cambria"),
        family.contains("consolas") || family.contains("courier") || family.contains("mono"),
    );
    let bold = text_block.bold;
    if mono {
        (if bold { "F6" } else { "F5" }, 0.6, true)
    } else if serif {
        (
            if bold { "F4" } else { "F3" },
            if bold { 0.54 } else { 0.5 },
            false,
        )
    } else {
        (
            if bold { "F2" } else { "F1" },
            if bold { 0.55 } else { 0.52 },
            false,
        )
    }
}

fn wrap_text(text: &str, max_width: f32, font_size: f32, char_width_factor: f32) -> Vec<String> {
    let max_chars = ((max_width / (font_size * char_width_factor)).floor() as usize).max(8);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate_len = if current.is_empty() {
                word.chars().count()
            } else {
                current.chars().count() + 1 + word.chars().count()
            };
            if candidate_len > max_chars && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            if word.chars().count() > max_chars {
                for ch in word.chars() {
                    if current.chars().count() >= max_chars {
                        lines.push(std::mem::take(&mut current));
                    }
                    current.push(ch);
                }
            } else {
                current.push_str(word);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn write_circle(cmd: &mut String, cx: f32, cy_pdf: f32, r: f32) {
    // Aproximação de círculo com 4 curvas Bézier (kappa).
    let k = 0.5523 * r;
    cmd.push_str(&format!(
        "{} {} m\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\nf\n",
        fmt(cx + r), fmt(cy_pdf),
        fmt(cx + r), fmt(cy_pdf + k), fmt(cx + k), fmt(cy_pdf + r), fmt(cx), fmt(cy_pdf + r),
        fmt(cx - k), fmt(cy_pdf + r), fmt(cx - r), fmt(cy_pdf + k), fmt(cx - r), fmt(cy_pdf),
        fmt(cx - r), fmt(cy_pdf - k), fmt(cx - k), fmt(cy_pdf - r), fmt(cx), fmt(cy_pdf - r),
        fmt(cx + k), fmt(cy_pdf - r), fmt(cx + r), fmt(cy_pdf - k), fmt(cx + r), fmt(cy_pdf),
    ));
}

fn draw_stroke(cmd: &mut String, stroke: &Stroke) {
    let color = pdf_color(stroke.color);
    let width = stroke.width.max(0.35);

    if is_arrow_stroke(stroke) {
        let p0 = stroke.points[0];
        let p1 = stroke.points[1];
        let p2 = stroke.points[2];
        let p4 = stroke.points[4];
        cmd.push_str(&format!(
            "q {color} RG {} w 1 J 1 j {} {} m {} {} l S {} {} m {} {} l S {} {} m {} {} l S Q\n",
            fmt(width),
            fmt(p0.x), fmt(pdf_y(p0.y)), fmt(p1.x), fmt(pdf_y(p1.y)),
            fmt(p1.x), fmt(pdf_y(p1.y)), fmt(p2.x), fmt(pdf_y(p2.y)),
            fmt(p1.x), fmt(pdf_y(p1.y)), fmt(p4.x), fmt(pdf_y(p4.y)),
        ));
        return;
    }

    let pts: Vec<(f32, f32)> = if stroke.smooth {
        smooth_stroke_points(&stroke.points, 4)
    } else {
        stroke.points.iter().map(|p| (p.x, p.y)).collect()
    };
    if pts.is_empty() {
        return;
    }
    if pts.len() == 1 {
        cmd.push_str(&format!("q {color} rg\n"));
        write_circle(
            cmd,
            pts[0].0,
            pdf_y(pts[0].1),
            (stroke.width * 0.5).max(0.8),
        );
        cmd.push_str("Q\n");
        return;
    }
    if stroke.filled && pts.len() >= 3 {
        cmd.push_str(&format!("q {color} rg {color} RG {} w 1 J 1 j\n", fmt(width)));
        cmd.push_str(&format!("{} {} m\n", fmt(pts[0].0), fmt(pdf_y(pts[0].1))));
        for (x, y) in pts.iter().skip(1) {
            cmd.push_str(&format!("{} {} l\n", fmt(*x), fmt(pdf_y(*y))));
        }
        cmd.push_str("h B Q\n");
        return;
    }
    cmd.push_str(&format!(
        "q {color} RG {width} w 1 J 1 j\n",
        width = fmt(width)
    ));
    cmd.push_str(&format!("{} {} m\n", fmt(pts[0].0), fmt(pdf_y(pts[0].1))));
    for (x, y) in pts.iter().skip(1) {
        cmd.push_str(&format!("{} {} l\n", fmt(*x), fmt(pdf_y(*y))));
    }
    cmd.push_str("S Q\n");
}

fn draw_text_block(cmd: &mut String, block: &TextBlock) {
    if block.content.is_empty() {
        return;
    }
    let (font, factor, mono) = font_resource(block);
    let font_size = block.font_size.max(4.0);
    let color = pdf_color(block.color);
    let wrap_width = block.width.max(80.0);
    let line_height = font_size * 1.25;
    let lines = wrap_text(&block.content, wrap_width, font_size, factor);
    let line_width_factor = if mono { factor } else { factor };

    let mut y = block.y + font_size;
    for line in &lines {
        let baseline_pdf = pdf_y(y);
        if !line.is_empty() {
            cmd.push_str(&format!(
                "q {color} rg BT /{font} {} Tf 1 0 0 1 {} {} Tm {} Tj ET Q\n",
                fmt(font_size),
                fmt(block.x),
                fmt(baseline_pdf),
                pdf_text_literal(line)
            ));
            let line_w = line.chars().count() as f32 * font_size * line_width_factor;
            if block.underline {
                let uy = baseline_pdf - font_size * 0.12;
                cmd.push_str(&format!(
                    "q {color} RG {} w {} {} m {} {} l S Q\n",
                    fmt((font_size * 0.06).max(0.5)),
                    fmt(block.x),
                    fmt(uy),
                    fmt(block.x + line_w),
                    fmt(uy)
                ));
            }
            if block.strikethrough {
                let sy = baseline_pdf + font_size * 0.3;
                cmd.push_str(&format!(
                    "q {color} RG {} w {} {} m {} {} l S Q\n",
                    fmt((font_size * 0.06).max(0.5)),
                    fmt(block.x),
                    fmt(sy),
                    fmt(block.x + line_w),
                    fmt(sy)
                ));
            }
        }
        y += line_height;
    }
}

fn build_page_content(page: &Page, paper: &PaperStyle) -> Vec<u8> {
    let mut cmd = String::new();
    // Fundo do papel (tom efetivo ligeiramente amarelado conforme a idade).
    let bg = paper.effective_base_color();
    cmd.push_str(&format!(
        "q {} rg 0 0 {} {} re f Q\n",
        pdf_color(bg),
        fmt(PAGE_W),
        fmt(PAGE_H)
    ));

    // O conteúdo é guardado em coordenadas lógicas fixas; a matriz abaixo
    // converte-as para os pontos PDF (72 DPI) de forma uniforme e consistente.
    let sx = PAGE_W / PAGE_LOGICAL_WIDTH;
    let sy = PAGE_H / PAGE_LOGICAL_HEIGHT;
    cmd.push_str(&format!(
        "q {} 0 0 {} 0 0 cm\n",
        fmt(sx),
        fmt(sy)
    ));

    for stroke in page.layers.strokes.iter().filter(|s| s.is_highlighter) {
        draw_stroke(&mut cmd, stroke);
    }
    for stroke in page.layers.strokes.iter().filter(|s| !s.is_highlighter) {
        draw_stroke(&mut cmd, stroke);
    }
    for tbl in &page.layers.tables {
        let c = pdf_color(tbl.color);
        let tw = tbl.total_width();
        let th = tbl.total_height();
        cmd.push_str(&format!("q {c} RG {} w\n", fmt(tbl.stroke_width.max(0.5))));
        cmd.push_str(&format!(
            "{} {} {} {} re S\n",
            fmt(tbl.x),
            fmt(pdf_y(tbl.y + th)),
            fmt(tw),
            fmt(th)
        ));
        let mut cx = tbl.x;
        for cw in &tbl.col_widths {
            cx += cw;
            cmd.push_str(&format!(
                "{} {} m {} {} l S\n",
                fmt(cx),
                fmt(pdf_y(tbl.y)),
                fmt(cx),
                fmt(pdf_y(tbl.y + th))
            ));
        }
        let mut ry = tbl.y;
        for rh in &tbl.row_heights {
            ry += rh;
            cmd.push_str(&format!(
                "{} {} m {} {} l S\n",
                fmt(tbl.x),
                fmt(pdf_y(ry)),
                fmt(tbl.x + tw),
                fmt(pdf_y(ry))
            ));
        }
        cmd.push_str("Q\n");
    }
    for block in &page.layers.text_blocks {
        draw_text_block(&mut cmd, block);
    }
    cmd.push_str("Q\n");

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    let _ = encoder.write_all(cmd.as_bytes());
    encoder.finish().unwrap_or_default()
}

/// Gera os bytes de um PDF com as páginas indicadas (por ordem).
pub fn generate_pdf(notebook: &Notebook, pages: &[PageNumber]) -> Vec<u8> {
    let mut doc = PdfDoc::new();
    let catalog_id = doc.reserve();
    let pages_id = doc.reserve();

    let mut font_ids = Vec::new();
    for (name, base) in FONT_RESOURCES {
        let id = doc.add(
            format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding /WinAnsiEncoding >>"
            )
            .into_bytes(),
        );
        font_ids.push((name, id));
    }
    let font_dict: String = font_ids
        .iter()
        .map(|(name, id)| format!("/{name} {id} 0 R "))
        .collect();

    let mut page_ids = Vec::new();
    for pn in pages {
        let Some(page) = notebook.page(*pn) else {
            continue;
        };
        let content = build_page_content(page, &notebook.paper_style);
        let content_id = doc.add(
            [
                format!(
                    "<< /Length {} /Filter /FlateDecode >>\nstream\n",
                    content.len()
                )
                .into_bytes(),
                content,
                b"\nendstream".to_vec(),
            ]
            .concat(),
        );
        let page_id = doc.add(
            format!(
                "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {} {}] /Resources << /Font << {font_dict}>> /ProcSet [/PDF /Text] >> /Contents {content_id} 0 R >>",
                fmt(PAGE_W),
                fmt(PAGE_H)
            )
            .into_bytes(),
        );
        page_ids.push(page_id);
    }

    let kids: String = page_ids.iter().map(|id| format!("{id} 0 R ")).collect();
    doc.set(
        pages_id,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.trim_end(),
            page_ids.len()
        )
        .into_bytes(),
    );
    doc.set(
        catalog_id,
        format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").into_bytes(),
    );
    doc.build()
}

/// Exporta as páginas selecionadas de um caderno para um ficheiro PDF.
pub fn export_pages_to_pdf(
    path: &Path,
    notebook: &Notebook,
    pages: &[PageNumber],
) -> Result<(), String> {
    if pages.is_empty() {
        return Err("Nenhuma página selecionada para exportar.".to_string());
    }
    let bytes = generate_pdf(notebook, pages);
    fs::write(path, bytes).map_err(|e| format!("Falha ao escrever o PDF: {e}"))
}

/// Estado do diálogo de exportação para PDF.
pub struct PdfExportModal {
    pub open: bool,
    pub notebook: Notebook,
    pub selected: Vec<bool>,
    pub notice: Option<(String, bool)>,
}

impl PdfExportModal {
    pub fn new(notebook: Notebook, preselect: &[PageNumber]) -> Self {
        let page_count = notebook.page_count();
        let mut selected = vec![false; page_count];
        if preselect.is_empty() {
            for s in &mut selected {
                *s = true;
            }
        } else {
            for pn in preselect {
                if let Some(slot) = selected.get_mut(pn.get() - 1) {
                    *slot = true;
                }
            }
        }
        Self {
            open: true,
            notebook,
            selected,
            notice: None,
        }
    }

    pub fn selected_pages(&self) -> Vec<PageNumber> {
        self.selected
            .iter()
            .enumerate()
            .filter(|(_, sel)| **sel)
            .filter_map(|(i, _)| PageNumber::new(i + 1))
            .collect()
    }

    pub fn select_all(&mut self) {
        for s in &mut self.selected {
            *s = true;
        }
    }

    pub fn clear_all(&mut self) {
        for s in &mut self.selected {
            *s = false;
        }
    }
}

pub fn sanitize_file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "caderno".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Desenha o diálogo de exportação PDF (páginas individuais, seleção ou todas).
pub fn draw_pdf_export_modal(ctx: &egui::Context, modal_slot: &mut Option<PdfExportModal>) {
    let Some(modal) = modal_slot.as_mut() else {
        return;
    };
    if !modal.open {
        *modal_slot = None;
        return;
    }
    let mut open = modal.open;
    let mut close_after = false;
    egui::Window::new("Exportar para PDF")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.strong(format!("Caderno: {}", modal.notebook.title));
            ui.add_space(4.0);
            ui.label("Escolha as páginas a exportar:");
            ui.horizontal(|ui| {
                if ui.button("Todas").clicked() {
                    modal.select_all();
                }
                if ui.button("Nenhuma").clicked() {
                    modal.clear_all();
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (idx, page) in modal.notebook.pages.iter().enumerate() {
                        let count = page.layers.strokes.len() + page.layers.text_blocks.len();
                        let label = if count > 0 {
                            format!("Página {}  ({} elemento(s))", idx + 1, count)
                        } else {
                            format!("Página {}  (vazia)", idx + 1)
                        };
                        ui.checkbox(&mut modal.selected[idx], label);
                    }
                });
            ui.separator();
            let selected_count = modal.selected.iter().filter(|s| **s).count();
            ui.label(format!("{selected_count} página(s) selecionada(s)"));
            ui.add_space(6.0);
            if ui
                .add_enabled(selected_count > 0, egui::Button::new("📄 Exportar PDF..."))
                .clicked()
            {
                let pages = modal.selected_pages();
                let default_name = format!("{}.pdf", sanitize_file_stem(&modal.notebook.title));
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Exportar PDF")
                    .add_filter("Documento PDF", &["pdf"])
                    .set_file_name(&default_name)
                    .save_file()
                {
                    match export_pages_to_pdf(&path, &modal.notebook, &pages) {
                        Ok(()) => {
                            modal.notice = Some((
                                format!("✓ PDF exportado com sucesso: {}", path.display()),
                                false,
                            ));
                        }
                        Err(err) => {
                            modal.notice = Some((format!("✗ {err}"), true));
                        }
                    }
                }
            }
            if let Some((msg, is_error)) = &modal.notice {
                let color = if *is_error {
                    egui::Color32::from_rgb(220, 90, 90)
                } else {
                    egui::Color32::from_rgb(90, 200, 120)
                };
                ui.colored_label(color, msg);
            }
            ui.add_space(4.0);
            if ui.button("Fechar").clicked() {
                close_after = true;
            }
        });
    modal.open = open && !close_after;
    if !modal.open {
        *modal_slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_model::{ColorRgba, CoverStyle, NotebookId, StrokeId, StrokePoint, TextBlockId};

    #[test]
    fn generates_valid_pdf_with_selected_pages() {
        let mut nb = Notebook::new(NotebookId::new("nb-pdf"), "PDF", CoverStyle::default());
        let p1 = PageNumber::new(1).unwrap();
        let page = nb.page_mut(p1).unwrap();
        page.layers.strokes.push(Stroke {
            id: StrokeId(1),
            color: ColorRgba::rgb(20, 30, 40),
            width: 2.0,
            smooth: true,
            is_highlighter: false,
            filled: false,
            points: vec![
                StrokePoint {
                    x: 10.0,
                    y: 10.0,
                    pressure: 1.0,
                },
                StrokePoint {
                    x: 50.0,
                    y: 80.0,
                    pressure: 1.0,
                },
                StrokePoint {
                    x: 120.0,
                    y: 40.0,
                    pressure: 1.0,
                },
            ],
        });
        page.layers.text_blocks.push(TextBlock {
            id: TextBlockId(1),
            x: 80.0,
            y: 100.0,
            width: 200.0,
            height: None,
            content: "Olá, ação e coração!\nSegunda linha".into(),
            font_size: 16.0,
            font_family: Some("Georgia".into()),
            bold: true,
            underline: true,
            strikethrough: false,
            color: ColorRgba::rgb(35, 35, 35),
        });

        let pdf = generate_pdf(&nb, &[p1]);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 1"));
        assert!(text.contains("/Type /Page"));

        let path = std::env::temp_dir().join(format!("caderno_pdf_{}.pdf", std::process::id()));
        export_pages_to_pdf(&path, &nb, &[p1]).unwrap();
        let written = fs::read(&path).unwrap();
        assert_eq!(written, pdf);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn empty_selection_is_rejected() {
        let nb = Notebook::new(NotebookId::new("nb-pdf2"), "PDF", CoverStyle::default());
        let path = std::env::temp_dir().join("never_written.pdf");
        assert!(export_pages_to_pdf(&path, &nb, &[]).is_err());
    }
}
