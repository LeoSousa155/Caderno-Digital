use std::num::NonZeroUsize;

use serde::{Deserialize, Serialize};

/// Cor RGBA de 8 bits por canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Número de página 1-indexed: 1, 2, 3, 4...
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PageNumber(pub NonZeroUsize);

impl PageNumber {
    pub fn new(value: usize) -> Option<Self> {
        NonZeroUsize::new(value).map(Self)
    }

    pub fn get(self) -> usize {
        self.0.get()
    }

    /// Retorna o par (esquerda, direita) da vista dupla 1-indexed:
    /// 1 -> (1, 2), 2 -> (1, 2), 3 -> (3, 4), 4 -> (3, 4), etc.
    pub fn spread_pair(self) -> (PageNumber, PageNumber) {
        let n = self.get();
        let left_val = if n % 2 == 1 { n } else { n - 1 };
        let right_val = left_val + 1;
        (
            PageNumber(NonZeroUsize::new(left_val).expect("left_val >= 1")),
            PageNumber(NonZeroUsize::new(right_val).expect("right_val >= 2")),
        )
    }

    pub fn is_left_page(self) -> bool {
        self.get() % 2 == 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StrokeId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextBlockId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TableId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageId(pub u64);

/// Ponto de um traço de caneta em coordenadas normalizadas ou lógicas da página.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    /// Pressão da caneta/mesa digitalizadora (0.0 a 1.0, padrão 1.0 para mouse).
    pub pressure: f32,
}

fn default_true() -> bool {
    true
}

/// Traço vetorial desenhado na camada de tinta ou marcador.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: StrokeId,
    pub color: ColorRgba,
    pub width: f32,
    #[serde(default = "default_true")]
    pub smooth: bool,
    #[serde(default)]
    pub is_highlighter: bool,
    #[serde(default)]
    pub filled: bool,
    pub points: Vec<StrokePoint>,
}

/// Bloco de texto digitado via teclado na camada de texto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    pub id: TextBlockId,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    #[serde(default)]
    pub height: Option<f32>,
    pub content: String,
    pub font_size: f32,
    /// Nome da fonte do sistema (ex.: "Segoe UI", "Georgia", "Consolas").
    pub font_family: Option<String>,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    pub color: ColorRgba,
}

/// Tabela vetorial redimensionável na página.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableElement {
    pub id: TableId,
    pub x: f32,
    pub y: f32,
    pub col_widths: Vec<f32>,
    pub row_heights: Vec<f32>,
    pub color: ColorRgba,
    pub stroke_width: f32,
}

impl TableElement {
    pub fn total_width(&self) -> f32 {
        self.col_widths.iter().sum::<f32>().max(20.0)
    }

    pub fn total_height(&self) -> f32 {
        self.row_heights.iter().sum::<f32>().max(20.0)
    }
}

/// Imagem inserida numa página (codificada em PNG para persistência portátil).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageImage {
    pub id: ImageId,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub rotation_rad: f32,
    pub png_bytes: Vec<u8>,
}

/// Camadas organizadas de uma página.
/// A camada de fundo/pauta vem do `PaperStyle` do caderno e a de ghosting
/// é resolvida dinamicamente pelo `GhostingResolver` a partir da página adjacente.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PageLayers {
    /// Camada de traços (caneta, marcador, formas / apagados pela borracha).
    pub strokes: Vec<Stroke>,
    /// Camada de blocos de texto (teclado).
    pub text_blocks: Vec<TextBlock>,
    /// Camada de tabelas com linhas e colunas redimensionáveis.
    #[serde(default)]
    pub tables: Vec<TableElement>,
    /// Camada de imagens incorporadas na página.
    #[serde(default)]
    pub images: Vec<PageImage>,
}

/// Representa uma única página física do caderno.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub number: PageNumber,
    pub layers: PageLayers,
}

impl Page {
    pub fn new(number: PageNumber) -> Self {
        Self {
            number,
            layers: PageLayers::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_number_is_strictly_one_indexed() {
        assert!(PageNumber::new(0).is_none());
        let p1 = PageNumber::new(1).unwrap();
        assert_eq!(p1.get(), 1);
        assert!(p1.is_left_page());
    }

    #[test]
    fn spread_pair_groups_pages_in_doubles() {
        let p1 = PageNumber::new(1).unwrap();
        let p2 = PageNumber::new(2).unwrap();
        let p3 = PageNumber::new(3).unwrap();
        let p4 = PageNumber::new(4).unwrap();

        assert_eq!(p1.spread_pair(), (p1, p2));
        assert_eq!(p2.spread_pair(), (p1, p2));
        assert_eq!(p3.spread_pair(), (p3, p4));
        assert_eq!(p4.spread_pair(), (p3, p4));
        assert!(!p2.is_left_page());
        assert!(p3.is_left_page());
    }
}
