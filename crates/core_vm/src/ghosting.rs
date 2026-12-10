use core_model::{GhostingConfig, Notebook, Page, PageNumber};

/// Dados resolvidos para renderização da camada de ghosting de uma página.
#[derive(Debug, Clone, PartialEq)]
pub struct GhostingLayerData<'a> {
    /// Página cujo conteúdo aparece suavemente no verso.
    pub source_page: &'a Page,
    /// Opacidade final aplicada (0.0 a 1.0).
    pub opacity: f32,
    /// Raio de desfoque para simular absorção na fibra do papel.
    pub blur_radius: f32,
    /// Indica se o conteúdo deve ser espelhado horizontalmente (verso da folha).
    pub mirror_horizontal: bool,
}

/// Calcula a página de origem do rasto sutil de tinta (ghosting).
///
/// Convenção física para vista dupla 1-indexed `(1,2), (3,4), (5,6)...`:
/// - Página ímpar `n >= 3` (ex.: 3, 5): o verso é a página `n - 1` (ex.: 2 por trás da 3).
/// - Página par `n >= 2` (ex.: 2, 4): o verso é a página `n + 1` (ex.: 5 por trás da 4).
pub struct GhostingResolver;

impl GhostingResolver {
    pub fn source_page_number(target: PageNumber) -> Option<PageNumber> {
        let n = target.get();
        if n % 2 == 1 {
            // Página 1 é a primeira folha; páginas 3, 5, ... têm n - 1 no verso.
            if n <= 1 {
                None
            } else {
                PageNumber::new(n - 1)
            }
        } else {
            // Páginas pares 2, 4, 6... têm n + 1 no verso.
            PageNumber::new(n + 1)
        }
    }

    pub fn resolve<'a>(notebook: &'a Notebook, target: PageNumber) -> Option<GhostingLayerData<'a>> {
        Self::resolve_with_config(notebook, target, &notebook.ghosting)
    }

    pub fn resolve_with_config<'a>(
        notebook: &'a Notebook,
        target: PageNumber,
        config: &GhostingConfig,
    ) -> Option<GhostingLayerData<'a>> {
        if !config.enabled || config.opacity <= 0.0 {
            return None;
        }

        let source_num = Self::source_page_number(target)?;
        let source_page = notebook.page(source_num)?;

        if source_page.layers.strokes.is_empty() && source_page.layers.text_blocks.is_empty() {
            return None;
        }

        Some(GhostingLayerData {
            source_page,
            opacity: config.opacity.clamp(0.0, 1.0),
            blur_radius: config.blur_radius.max(0.0),
            mirror_horizontal: true,
        })
    }
}
