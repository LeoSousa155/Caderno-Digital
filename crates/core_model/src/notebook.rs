use std::num::NonZeroUsize;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::page::{ColorRgba, Page, PageNumber, Stroke};

/// Identificador único de um caderno.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NotebookId(pub String);

impl NotebookId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// Estilo da capa do caderno na estante.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoverStyle {
    /// Cor sólida (ex.: couro azul, verde musgo, terracota).
    SolidColor { color: ColorRgba },
    /// Desenho vetorial personalizado sobre uma cor base.
    CustomDrawing {
        background: ColorRgba,
        strokes: Vec<Stroke>,
    },
    /// Imagem personalizada carregada pelo utilizador.
    Image {
        path: PathBuf,
        fallback_color: ColorRgba,
    },
}

impl Default for CoverStyle {
    fn default() -> Self {
        Self::SolidColor {
            color: ColorRgba::rgb(48, 84, 120),
        }
    }
}

/// Padrão visual da folha de papel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperPattern {
    /// Folha pautada clássica.
    Ruled,
    /// Folha quadriculada.
    Grid,
    /// Folha pontilhada.
    DotGrid,
    /// Folha de partituras (pentagramas musicais de 5 linhas).
    MusicStaff,
    /// Folha com grelha isométrica.
    Isometric,
    /// Folha método Cornell (margem de tópicos, notas e resumo).
    Cornell,
    /// Folha lisa.
    Blank,
}

/// Aparência realista do papel (tonalidade configurável por idade, textura e pauta).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperStyle {
    /// Idade do papel: `0.0` (branco novo) até `1.0` (amarelado/envelhecido).
    pub paper_age: f32,
    /// Intensidade de textura/ruído do papel (`0.0` liso até `1.0` texturizado).
    pub paper_noise: f32,
    /// Cor das linhas da pauta/grade.
    pub line_color: ColorRgba,
    /// Cor da linha de margem vertical (opcional).
    pub margin_color: Option<ColorRgba>,
    /// Espaçamento entre linhas em pontos lógicos.
    pub line_spacing: f32,
    /// Padrão da folha.
    pub pattern: PaperPattern,
}

impl PaperStyle {
    pub fn with_pattern_and_age(pattern: PaperPattern, paper_age: f32) -> Self {
        Self {
            paper_age: paper_age.clamp(0.0, 1.0),
            ..Self::default_with_pattern(pattern)
        }
    }

    pub fn default_with_pattern(pattern: PaperPattern) -> Self {
        Self {
            paper_age: 0.45,
            paper_noise: 0.25,
            line_color: ColorRgba::rgba(130, 142, 156, 145),
            margin_color: None,
            line_spacing: 26.0,
            pattern,
        }
    }

    /// Calcula a cor base do papel interpolando entre branco novo (`0.0`) e creme envelhecido (`1.0`).
    pub fn effective_base_color(&self) -> ColorRgba {
        let t = self.paper_age.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| -> u8 {
            (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
        };
        ColorRgba::rgb(lerp(252, 238), lerp(251, 222), lerp(248, 184))
    }
}

impl Default for PaperStyle {
    fn default() -> Self {
        Self::default_with_pattern(PaperPattern::Ruled)
    }
}

/// Configuração do efeito sutil de tinta atravessando o verso da folha (ghosting).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GhostingConfig {
    pub enabled: bool,
    /// Opacidade suave (0.0 a 1.0), recomendada entre 0.04 e 0.12.
    pub opacity: f32,
    /// Raio de desfoque sutil para simular a difusão na fibra do papel.
    pub blur_radius: f32,
}

impl Default for GhostingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            opacity: 0.08,
            blur_radius: 1.5,
        }
    }
}

/// Entidade principal de um caderno digital.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notebook {
    pub id: NotebookId,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub group: Option<String>,
    pub cover: CoverStyle,
    /// Páginas 1-indexed armazenadas em ordem sequencial (sempre em número par >= 2).
    pub pages: Vec<Page>,
    /// Última página editada (1-indexed) para reabrir diretamente nela.
    pub last_edited_page: PageNumber,
    pub paper_style: PaperStyle,
    pub ghosting: GhostingConfig,
}

impl Notebook {
    /// Cria um novo caderno com pelo menos 1 par de páginas (1 e 2).
    pub fn new(id: NotebookId, title: impl Into<String>, cover: CoverStyle) -> Self {
        Self {
            id,
            title: title.into(),
            description: String::new(),
            group: None,
            cover,
            pages: vec![
                Page::new(PageNumber::new(1).expect("1 is non-zero")),
                Page::new(PageNumber::new(2).expect("2 is non-zero")),
            ],
            last_edited_page: PageNumber::new(1).expect("1 is non-zero"),
            paper_style: PaperStyle::default(),
            ghosting: GhostingConfig::default(),
        }
    }

    /// Total de páginas atualmente no caderno (sempre múltiplo de 2).
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Obtém uma página 1-indexed (se existir).
    pub fn page(&self, number: PageNumber) -> Option<&Page> {
        self.pages.get(number.get() - 1)
    }

    /// Obtém uma página mutável 1-indexed (se existir).
    pub fn page_mut(&mut self, number: PageNumber) -> Option<&mut Page> {
        self.pages.get_mut(number.get() - 1)
    }

    /// Garante que o caderno possui páginas suficientes até o par que contém `target_page`,
    /// criando novas páginas automaticamente em pares: (1,2), (3,4), (5,6)...
    pub fn ensure_pair_for_page(&mut self, target_page: PageNumber) -> (PageNumber, PageNumber) {
        let (left, right) = target_page.spread_pair();
        while self.pages.len() < right.get() {
            let next_num = NonZeroUsize::new(self.pages.len() + 1).expect("len + 1 >= 1");
            self.pages.push(Page::new(PageNumber(next_num)));
        }
        (left, right)
    }

    /// Atualiza a última página editada (validando que ela existe).
    pub fn mark_page_edited(&mut self, page: PageNumber) {
        self.ensure_pair_for_page(page);
        self.last_edited_page = page;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_notebook_starts_with_one_pair_and_page_1() {
        let nb = Notebook::new(
            NotebookId::new("n1"),
            "Caderno",
            CoverStyle::default(),
        );
        assert_eq!(nb.page_count(), 2);
        assert_eq!(nb.last_edited_page.get(), 1);
        assert!(nb.page(PageNumber::new(1).unwrap()).is_some());
        assert!(nb.page(PageNumber::new(2).unwrap()).is_some());
        assert!(nb.page(PageNumber::new(3).unwrap()).is_none());
    }

    #[test]
    fn ensure_pair_creates_even_pages_and_mark_edited_updates_last_page() {
        let mut nb = Notebook::new(
            NotebookId::new("n1"),
            "Caderno",
            CoverStyle::default(),
        );
        let p5 = PageNumber::new(5).unwrap();
        let spread = nb.ensure_pair_for_page(p5);
        assert_eq!(spread, (PageNumber::new(5).unwrap(), PageNumber::new(6).unwrap()));
        assert_eq!(nb.page_count(), 6);

        nb.mark_page_edited(PageNumber::new(4).unwrap());
        assert_eq!(nb.last_edited_page.get(), 4);
    }

    #[test]
    fn paper_age_interpolates_from_white_to_aged_yellow() {
        let fresh = PaperStyle::with_pattern_and_age(PaperPattern::Ruled, 0.0);
        let aged = PaperStyle::with_pattern_and_age(PaperPattern::Ruled, 1.0);
        let c_fresh = fresh.effective_base_color();
        let c_aged = aged.effective_base_color();
        assert!(c_fresh.b > c_aged.b);
        assert!(c_fresh.r >= c_aged.r);
    }
}
