use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::notebook::{CoverStyle, GhostingConfig, Notebook, NotebookId, PaperPattern, PaperStyle};
use crate::page::{
    ColorRgba, ImageId, Page, PageImage, PageLayers, PageNumber, Stroke, StrokeId, StrokePoint,
    TableElement, TableId, TextBlock, TextBlockId,
};
use crate::persistence::ModelError;

/// Extensão dos ficheiros de caderno no formato binário compacto.
pub const NOTEBOOK_FILE_EXTENSION: &str = "cdnb";
const MAGIC: &[u8; 4] = b"CDNB";
const FORMAT_VERSION_V1: u8 = 1;
const FORMAT_VERSION_V2: u8 = 2;
const FORMAT_VERSION: u8 = 3;

fn storage_err(msg: impl Into<String>) -> ModelError {
    ModelError::StorageFailure(msg.into())
}

// ---------------------------------------------------------------------------
// Escrita binária
// ---------------------------------------------------------------------------

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn bool(&mut self, v: bool) {
        self.u8(if v { 1 } else { 0 });
    }

    fn varint(&mut self, mut v: u64) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }

    fn color(&mut self, c: ColorRgba) {
        self.buf.extend_from_slice(&[c.r, c.g, c.b, c.a]);
    }

    fn str(&mut self, s: &str) {
        self.varint(s.len() as u64);
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn opt_str(&mut self, s: &Option<String>) {
        match s {
            None => self.u8(0),
            Some(v) => {
                self.u8(1);
                self.str(v);
            }
        }
    }

    fn opt_f32(&mut self, v: Option<f32>) {
        match v {
            None => self.u8(0),
            Some(x) => {
                self.u8(1);
                self.f32(x);
            }
        }
    }

    fn page_number(&mut self, p: PageNumber) {
        self.varint(p.get() as u64);
    }

    fn point(&mut self, p: &StrokePoint) {
        self.f32(p.x);
        self.f32(p.y);
        // Pressão quantizada em 8 bits mantém o traço visualmente idêntico
        // (e o ficheiro bastante mais compacto).
        self.u8((p.pressure.clamp(0.0, 1.0) * 255.0).round() as u8);
    }

    fn stroke(&mut self, s: &Stroke) {
        self.varint(s.id.0);
        self.color(s.color);
        self.f32(s.width);
        let mut flags = 0u8;
        if s.smooth {
            flags |= 1;
        }
        if s.is_highlighter {
            flags |= 2;
        }
        if s.filled {
            flags |= 4;
        }
        self.u8(flags);
        self.varint(s.points.len() as u64);
        for p in &s.points {
            self.point(p);
        }
    }

    fn bytes(&mut self, data: &[u8]) {
        self.varint(data.len() as u64);
        self.buf.extend_from_slice(data);
    }

    fn table(&mut self, t: &TableElement) {
        self.varint(t.id.0);
        self.f32(t.x);
        self.f32(t.y);
        self.varint(t.col_widths.len() as u64);
        for w in &t.col_widths {
            self.f32(*w);
        }
        self.varint(t.row_heights.len() as u64);
        for h in &t.row_heights {
            self.f32(*h);
        }
        self.color(t.color);
        self.f32(t.stroke_width);
    }

    fn page_image(&mut self, img: &PageImage) {
        self.varint(img.id.0);
        self.f32(img.x);
        self.f32(img.y);
        self.f32(img.width);
        self.f32(img.height);
        self.f32(img.rotation_rad);
        self.bytes(&img.png_bytes);
    }

    fn text_block(&mut self, t: &TextBlock) {
        self.varint(t.id.0);
        self.f32(t.x);
        self.f32(t.y);
        self.f32(t.width);
        self.opt_f32(t.height);
        self.str(&t.content);
        self.f32(t.font_size);
        self.opt_str(&t.font_family);
        let mut flags = 0u8;
        if t.bold {
            flags |= 1;
        }
        if t.underline {
            flags |= 2;
        }
        if t.strikethrough {
            flags |= 4;
        }
        self.u8(flags);
        self.color(t.color);
    }

    fn page(&mut self, p: &Page) {
        self.page_number(p.number);
        self.varint(p.layers.strokes.len() as u64);
        for s in &p.layers.strokes {
            self.stroke(s);
        }
        self.varint(p.layers.text_blocks.len() as u64);
        for t in &p.layers.text_blocks {
            self.text_block(t);
        }
        self.varint(p.layers.tables.len() as u64);
        for tbl in &p.layers.tables {
            self.table(tbl);
        }
        self.varint(p.layers.images.len() as u64);
        for img in &p.layers.images {
            self.page_image(img);
        }
    }

    fn cover(&mut self, cover: &CoverStyle) {
        match cover {
            CoverStyle::SolidColor { color } => {
                self.u8(0);
                self.color(*color);
            }
            CoverStyle::CustomDrawing {
                background,
                strokes,
            } => {
                self.u8(1);
                self.color(*background);
                self.varint(strokes.len() as u64);
                for s in strokes {
                    self.stroke(s);
                }
            }
            CoverStyle::Image {
                path,
                fallback_color,
            } => {
                self.u8(2);
                self.str(&path.to_string_lossy());
                self.color(*fallback_color);
            }
        }
    }

    fn paper_pattern(&mut self, p: PaperPattern) {
        self.u8(match p {
            PaperPattern::Ruled => 0,
            PaperPattern::Grid => 1,
            PaperPattern::DotGrid => 2,
            PaperPattern::MusicStaff => 3,
            PaperPattern::Isometric => 4,
            PaperPattern::Cornell => 5,
            PaperPattern::Blank => 6,
        });
    }

    fn paper_style(&mut self, p: &PaperStyle) {
        self.f32(p.paper_age);
        self.f32(p.paper_noise);
        self.color(p.line_color);
        match p.margin_color {
            None => self.u8(0),
            Some(c) => {
                self.u8(1);
                self.color(c);
            }
        }
        self.f32(p.line_spacing);
        self.paper_pattern(p.pattern);
    }

    fn ghosting(&mut self, g: &GhostingConfig) {
        self.bool(g.enabled);
        self.f32(g.opacity);
        self.f32(g.blur_radius);
    }

    fn notebook(&mut self, nb: &Notebook) {
        self.str(&nb.id.0);
        self.str(&nb.title);
        self.str(&nb.description);
        let legacy_group = nb.tags.first().cloned().or_else(|| nb.group.clone());
        self.opt_str(&legacy_group);
        self.varint(nb.tags.len() as u64);
        for tag in &nb.tags {
            self.str(tag);
        }
        self.cover(&nb.cover);
        self.varint(nb.pages.len() as u64);
        for p in &nb.pages {
            self.page(p);
        }
        self.page_number(nb.last_edited_page);
        self.paper_style(&nb.paper_style);
        self.ghosting(&nb.ghosting);
    }
}

// ---------------------------------------------------------------------------
// Leitura binária
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], ModelError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or_else(|| storage_err("ficheiro de caderno truncado"))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, ModelError> {
        Ok(self.take(1)?[0])
    }

    fn bool(&mut self) -> Result<bool, ModelError> {
        Ok(self.u8()? != 0)
    }

    fn varint(&mut self) -> Result<u64, ModelError> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.u8()?;
            if shift >= 64 {
                return Err(storage_err("varint inválido no ficheiro de caderno"));
            }
            result |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
        }
    }

    fn usize(&mut self) -> Result<usize, ModelError> {
        let v = self.varint()?;
        usize::try_from(v).map_err(|_| storage_err("valor fora do intervalo"))
    }

    fn f32(&mut self) -> Result<f32, ModelError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| storage_err("leitura f32 inválida"))?;
        Ok(f32::from_bits(u32::from_le_bytes(bytes)))
    }

    fn color(&mut self) -> Result<ColorRgba, ModelError> {
        let b = self.take(4)?;
        Ok(ColorRgba {
            r: b[0],
            g: b[1],
            b: b[2],
            a: b[3],
        })
    }

    fn str(&mut self) -> Result<String, ModelError> {
        let len = self.usize()?;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| storage_err("texto UTF-8 inválido"))
    }

    fn opt_str(&mut self) -> Result<Option<String>, ModelError> {
        if self.bool()? {
            Ok(Some(self.str()?))
        } else {
            Ok(None)
        }
    }

    fn opt_f32(&mut self) -> Result<Option<f32>, ModelError> {
        if self.bool()? {
            Ok(Some(self.f32()?))
        } else {
            Ok(None)
        }
    }

    fn page_number(&mut self) -> Result<PageNumber, ModelError> {
        let n = self.usize()?;
        PageNumber::new(n).ok_or_else(|| storage_err("número de página inválido"))
    }

    fn point(&mut self) -> Result<StrokePoint, ModelError> {
        let x = self.f32()?;
        let y = self.f32()?;
        let pressure = self.u8()? as f32 / 255.0;
        Ok(StrokePoint { x, y, pressure })
    }

    fn stroke(&mut self, version: u8) -> Result<Stroke, ModelError> {
        let id = StrokeId(self.varint()?);
        let color = self.color()?;
        let width = self.f32()?;
        let (smooth, is_highlighter, filled) = if version >= 2 {
            let flags = self.u8()?;
            (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0)
        } else {
            (self.bool()?, false, false)
        };
        let len = self.usize()?;
        let mut points = Vec::with_capacity(len.min(1_000_000));
        for _ in 0..len {
            points.push(self.point()?);
        }
        Ok(Stroke {
            id,
            color,
            width,
            smooth,
            is_highlighter,
            filled,
            points,
        })
    }

    fn bytes(&mut self) -> Result<Vec<u8>, ModelError> {
        let len = self.usize()?;
        Ok(self.take(len)?.to_vec())
    }

    fn table(&mut self) -> Result<TableElement, ModelError> {
        let id = TableId(self.varint()?);
        let x = self.f32()?;
        let y = self.f32()?;
        let col_len = self.usize()?;
        let mut col_widths = Vec::with_capacity(col_len.min(200));
        for _ in 0..col_len {
            col_widths.push(self.f32()?);
        }
        let row_len = self.usize()?;
        let mut row_heights = Vec::with_capacity(row_len.min(200));
        for _ in 0..row_len {
            row_heights.push(self.f32()?);
        }
        let color = self.color()?;
        let stroke_width = self.f32()?;
        Ok(TableElement {
            id,
            x,
            y,
            col_widths,
            row_heights,
            color,
            stroke_width,
        })
    }

    fn page_image(&mut self, version: u8) -> Result<PageImage, ModelError> {
        let id = ImageId(self.varint()?);
        let x = self.f32()?;
        let y = self.f32()?;
        let width = self.f32()?;
        let height = self.f32()?;
        let rotation_rad = if version >= 3 { self.f32()? } else { 0.0 };
        let png_bytes = self.bytes()?;
        Ok(PageImage {
            id,
            x,
            y,
            width,
            height,
            rotation_rad,
            png_bytes,
        })
    }

    fn text_block(&mut self) -> Result<TextBlock, ModelError> {
        let id = TextBlockId(self.varint()?);
        let x = self.f32()?;
        let y = self.f32()?;
        let width = self.f32()?;
        let height = self.opt_f32()?;
        let content = self.str()?;
        let font_size = self.f32()?;
        let font_family = self.opt_str()?;
        let flags = self.u8()?;
        let color = self.color()?;
        Ok(TextBlock {
            id,
            x,
            y,
            width,
            height,
            content,
            font_size,
            font_family,
            bold: flags & 1 != 0,
            underline: flags & 2 != 0,
            strikethrough: flags & 4 != 0,
            color,
        })
    }

    fn page(&mut self, version: u8) -> Result<Page, ModelError> {
        let number = self.page_number()?;
        let stroke_count = self.usize()?;
        let mut strokes = Vec::with_capacity(stroke_count.min(1_000_000));
        for _ in 0..stroke_count {
            strokes.push(self.stroke(version)?);
        }
        let text_count = self.usize()?;
        let mut text_blocks = Vec::with_capacity(text_count.min(1_000_000));
        for _ in 0..text_count {
            text_blocks.push(self.text_block()?);
        }
        let (tables, images) = if version >= 2 {
            let tbl_count = self.usize()?;
            let mut tables = Vec::with_capacity(tbl_count.min(100_000));
            for _ in 0..tbl_count {
                tables.push(self.table()?);
            }
            let img_count = self.usize()?;
            let mut images = Vec::with_capacity(img_count.min(100_000));
            for _ in 0..img_count {
                images.push(self.page_image(version)?);
            }
            (tables, images)
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(Page {
            number,
            layers: PageLayers {
                strokes,
                text_blocks,
                tables,
                images,
            },
        })
    }

    fn cover(&mut self, version: u8) -> Result<CoverStyle, ModelError> {
        match self.u8()? {
            0 => Ok(CoverStyle::SolidColor {
                color: self.color()?,
            }),
            1 => {
                let background = self.color()?;
                let count = self.usize()?;
                let mut strokes = Vec::with_capacity(count.min(1_000_000));
                for _ in 0..count {
                    strokes.push(self.stroke(version)?);
                }
                Ok(CoverStyle::CustomDrawing {
                    background,
                    strokes,
                })
            }
            2 => {
                let path = self.str()?;
                let fallback_color = self.color()?;
                Ok(CoverStyle::Image {
                    path: path.into(),
                    fallback_color,
                })
            }
            _ => Err(storage_err("estilo de capa desconhecido")),
        }
    }

    fn paper_pattern(&mut self) -> Result<PaperPattern, ModelError> {
        match self.u8()? {
            0 => Ok(PaperPattern::Ruled),
            1 => Ok(PaperPattern::Grid),
            2 => Ok(PaperPattern::DotGrid),
            3 => Ok(PaperPattern::MusicStaff),
            4 => Ok(PaperPattern::Isometric),
            5 => Ok(PaperPattern::Cornell),
            6 => Ok(PaperPattern::Blank),
            _ => Err(storage_err("padrão de papel desconhecido")),
        }
    }

    fn paper_style(&mut self) -> Result<PaperStyle, ModelError> {
        let paper_age = self.f32()?;
        let paper_noise = self.f32()?;
        let line_color = self.color()?;
        let margin_color = if self.bool()? {
            Some(self.color()?)
        } else {
            None
        };
        let line_spacing = self.f32()?;
        let pattern = self.paper_pattern()?;
        Ok(PaperStyle {
            paper_age,
            paper_noise,
            line_color,
            margin_color,
            line_spacing,
            pattern,
        })
    }

    fn ghosting(&mut self) -> Result<GhostingConfig, ModelError> {
        Ok(GhostingConfig {
            enabled: self.bool()?,
            opacity: self.f32()?,
            blur_radius: self.f32()?,
        })
    }

    fn notebook(&mut self, version: u8) -> Result<Notebook, ModelError> {
        let id = NotebookId(self.str()?);
        let title = self.str()?;
        let description = self.str()?;
        let group = self.opt_str()?;
        let tags = if version >= 2 {
            let count = self.usize()?;
            let mut tags = Vec::with_capacity(count.min(1_000));
            for _ in 0..count {
                tags.push(self.str()?);
            }
            tags
        } else {
            Vec::new()
        };
        let cover = self.cover(version)?;
        let page_count = self.usize()?;
        if page_count == 0 {
            return Err(storage_err("caderno sem páginas"));
        }
        let mut pages = Vec::with_capacity(page_count.min(1_000_000));
        for _ in 0..page_count {
            pages.push(self.page(version)?);
        }
        let last_edited_page = self.page_number()?;
        let paper_style = self.paper_style()?;
        let ghosting = self.ghosting()?;
        let mut nb = Notebook {
            id,
            title,
            description,
            group,
            tags,
            cover,
            pages,
            last_edited_page,
            paper_style,
            ghosting,
        };
        nb.migrate_legacy_group_to_tags();
        Ok(nb)
    }
}

/// Codifica um caderno no formato binário compacto (cabeçalho + payload Deflate).
pub fn encode_notebook(notebook: &Notebook) -> Result<Vec<u8>, ModelError> {
    let mut writer = Writer::new();
    writer.notebook(notebook);

    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(&writer.buf)
        .map_err(|e| storage_err(e.to_string()))?;
    let compressed = encoder.finish().map_err(|e| storage_err(e.to_string()))?;

    let mut out = Vec::with_capacity(5 + compressed.len());
    out.extend_from_slice(MAGIC);
    out.push(FORMAT_VERSION);
    out.extend_from_slice(&compressed);
    Ok(out)
}

/// Decodifica um caderno a partir do formato binário compacto ou, em fallback,
/// de um ficheiro JSON legado.
pub fn decode_notebook(bytes: &[u8]) -> Result<Notebook, ModelError> {
    if bytes.starts_with(MAGIC) {
        if bytes.len() < 5 {
            return Err(storage_err("ficheiro de caderno inválido"));
        }
        let version = bytes[4];
        if version != FORMAT_VERSION
            && version != FORMAT_VERSION_V2
            && version != FORMAT_VERSION_V1
        {
            return Err(storage_err(format!(
                "versão de formato não suportada: {version}"
            )));
        }
        let mut decoder = DeflateDecoder::new(&bytes[5..]);
        let mut raw = Vec::new();
        decoder
            .read_to_end(&mut raw)
            .map_err(|e| storage_err(format!("falha ao descomprimir: {e}")))?;
        let mut reader = Reader::new(&raw);
        return reader.notebook(version);
    }

    // Compatibilidade com ficheiros JSON antigos.
    let mut nb = serde_json::from_slice::<Notebook>(bytes)
        .map_err(|e| storage_err(format!("formato de caderno não reconhecido: {e}")))?;
    nb.migrate_legacy_group_to_tags();
    Ok(nb)
}

/// Escreve um caderno para um ficheiro portátil `.cdnb`.
pub fn write_notebook_file(path: &Path, notebook: &Notebook) -> Result<(), ModelError> {
    let bytes = encode_notebook(notebook)?;
    fs::write(path, bytes).map_err(|e| storage_err(e.to_string()))
}

/// Lê um caderno de um ficheiro `.cdnb` (ou JSON legado).
pub fn read_notebook_file(path: &Path) -> Result<Notebook, ModelError> {
    let bytes = fs::read(path).map_err(|e| storage_err(e.to_string()))?;
    decode_notebook(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::CoverStyle;

    fn sample_notebook() -> Notebook {
        let mut nb = Notebook::new(
            NotebookId::new("nb-codec"),
            "Caderno de Teste ção",
            CoverStyle::CustomDrawing {
                background: ColorRgba::rgb(10, 20, 30),
                strokes: vec![Stroke {
                    id: StrokeId(7),
                    color: ColorRgba::rgba(200, 100, 50, 255),
                    width: 2.5,
                    smooth: true,
                    is_highlighter: false,
                    filled: false,
                    points: vec![
                        StrokePoint {
                            x: 12.5,
                            y: 34.25,
                            pressure: 1.0,
                        },
                        StrokePoint {
                            x: 56.0,
                            y: 78.0,
                            pressure: 0.0,
                        },
                    ],
                }],
            },
        );
        nb.description = "Descrição com acentos: ação, coração".into();
        nb.tags = vec!["Estudos".into(), "Matemática".into()];
        nb.group = Some("Estudos".into());
        nb.paper_style = PaperStyle::with_pattern_and_age(PaperPattern::DotGrid, 0.8);
        nb.paper_style.margin_color = Some(ColorRgba::rgba(196, 92, 92, 160));
        nb.ghosting.enabled = false;
        let p1 = PageNumber::new(1).unwrap();
        let page = nb.page_mut(p1).unwrap();
        page.layers.strokes.push(Stroke {
            id: StrokeId(1),
            color: ColorRgba::rgb(28, 42, 68),
            width: 2.2,
            smooth: true,
            is_highlighter: true,
            filled: false,
            points: vec![
                StrokePoint {
                    x: 10.0,
                    y: 20.0,
                    pressure: 1.0,
                },
                StrokePoint {
                    x: 30.0,
                    y: 40.0,
                    pressure: 0.0,
                },
            ],
        });
        page.layers.text_blocks.push(TextBlock {
            id: TextBlockId(1),
            x: 100.0,
            y: 120.0,
            width: 220.0,
            height: Some(48.0),
            content: "Olá mundo! Ação".into(),
            font_size: 16.0,
            font_family: Some("Georgia".into()),
            bold: true,
            underline: true,
            strikethrough: false,
            color: ColorRgba::rgb(35, 35, 35),
        });
        page.layers.tables.push(TableElement {
            id: TableId(1),
            x: 40.0,
            y: 60.0,
            col_widths: vec![80.0, 120.0],
            row_heights: vec![30.0, 40.0, 35.0],
            color: ColorRgba::rgb(30, 30, 30),
            stroke_width: 1.5,
        });
        page.layers.images.push(PageImage {
            id: ImageId(1),
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 80.0,
            rotation_rad: 0.35,
            png_bytes: vec![137, 80, 78, 71],
        });
        nb
    }

    #[test]
    fn binary_codec_roundtrips_notebook_compactly() {
        let nb = sample_notebook();
        let json = serde_json::to_string_pretty(&nb).unwrap();
        let encoded = encode_notebook(&nb).unwrap();
        assert!(encoded.starts_with(MAGIC));
        assert!(
            encoded.len() < json.len() / 2,
            "binário ({}) devia ser bem menor que JSON ({})",
            encoded.len(),
            json.len()
        );

        let decoded = decode_notebook(&encoded).unwrap();
        assert_eq!(decoded.id, nb.id);
        assert_eq!(decoded.title, nb.title);
        assert_eq!(decoded.description, nb.description);
        assert_eq!(decoded.group, nb.group);
        assert_eq!(decoded.cover, nb.cover);
        assert_eq!(decoded.paper_style, nb.paper_style);
        assert_eq!(decoded.ghosting, nb.ghosting);
        assert_eq!(decoded.last_edited_page, nb.last_edited_page);
        assert_eq!(decoded.pages.len(), nb.pages.len());
        let p1 = PageNumber::new(1).unwrap();
        let orig = nb.page(p1).unwrap();
        let got = decoded.page(p1).unwrap();
        assert_eq!(orig.layers.strokes.len(), got.layers.strokes.len());
        assert_eq!(orig.layers.strokes[0].id, got.layers.strokes[0].id);
        assert_eq!(
            orig.layers.strokes[0].points[0].x,
            got.layers.strokes[0].points[0].x
        );
        assert!(
            (orig.layers.strokes[0].points[0].pressure - got.layers.strokes[0].points[0].pressure)
                .abs()
                < 0.01
        );
        assert_eq!(orig.layers.text_blocks, got.layers.text_blocks);
        assert_eq!(orig.layers.tables, got.layers.tables);
        assert_eq!(orig.layers.images, got.layers.images);
        assert_eq!(orig.layers.strokes[0].is_highlighter, got.layers.strokes[0].is_highlighter);
        assert_eq!(decoded.tags, nb.tags);
    }

    #[test]
    fn decode_accepts_legacy_json() {
        let nb = sample_notebook();
        let json = serde_json::to_vec(&nb).unwrap();
        let decoded = decode_notebook(&json).unwrap();
        assert_eq!(decoded.id, nb.id);
        assert_eq!(decoded.pages.len(), nb.pages.len());
    }

    #[test]
    fn ficheiro_portatil_roundtrip() {
        let nb = sample_notebook();
        let path =
            std::env::temp_dir().join(format!("caderno_portatil_{}.cdnb", std::process::id()));
        write_notebook_file(&path, &nb).unwrap();
        let loaded = read_notebook_file(&path).unwrap();
        assert_eq!(loaded.id, nb.id);
        let _ = fs::remove_file(path);
    }
}
