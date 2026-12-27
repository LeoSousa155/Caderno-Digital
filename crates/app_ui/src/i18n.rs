use core_model::{Language, PaperPattern, PaperTheme, ShelfTheme};

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub lang: Language,
}

impl Strings {
    pub fn new(lang: Language) -> Self {
        Self { lang }
    }

    pub fn language_name(lang: Language) -> &'static str {
        match lang {
            Language::Pt => "Português",
            Language::En => "English",
            Language::Es => "Español",
        }
    }

    pub fn shelf_theme_name(&self, theme: ShelfTheme) -> &'static str {
        match (self.lang, theme) {
            (Language::Pt, ShelfTheme::ClassicWood) => "Madeira Clássica",
            (Language::Pt, ShelfTheme::DarkWalnut) => "Nogueira Escura",
            (Language::Pt, ShelfTheme::LightOak) => "Carvalho Claro",
            (Language::Pt, ShelfTheme::Slate) => "Ardósia Moderna",
            (Language::En, ShelfTheme::ClassicWood) => "Classic Wood",
            (Language::En, ShelfTheme::DarkWalnut) => "Dark Walnut",
            (Language::En, ShelfTheme::LightOak) => "Light Oak",
            (Language::En, ShelfTheme::Slate) => "Modern Slate",
            (Language::Es, ShelfTheme::ClassicWood) => "Madera Clásica",
            (Language::Es, ShelfTheme::DarkWalnut) => "Nogal Oscuro",
            (Language::Es, ShelfTheme::LightOak) => "Roble Claro",
            (Language::Es, ShelfTheme::Slate) => "Pizarra Moderna",
        }
    }

    pub fn paper_theme_name(&self, theme: PaperTheme) -> &'static str {
        match (self.lang, theme) {
            (Language::Pt, PaperTheme::ClassicPaper) => "Papel Clássico",
            (Language::Pt, PaperTheme::WarmSepia) => "Sépia Quente",
            (Language::Pt, PaperTheme::DarkSlate) => "Escuro Ardósia",
            (Language::Pt, PaperTheme::Midnight) => "Meia-Noite",
            (Language::Pt, PaperTheme::Forest) => "Verde Noturno",
            (Language::En, PaperTheme::ClassicPaper) => "Classic Paper",
            (Language::En, PaperTheme::WarmSepia) => "Warm Sepia",
            (Language::En, PaperTheme::DarkSlate) => "Dark Slate",
            (Language::En, PaperTheme::Midnight) => "Midnight",
            (Language::En, PaperTheme::Forest) => "Night Forest",
            (Language::Es, PaperTheme::ClassicPaper) => "Papel Clásico",
            (Language::Es, PaperTheme::WarmSepia) => "Sepia Cálido",
            (Language::Es, PaperTheme::DarkSlate) => "Pizarra Oscura",
            (Language::Es, PaperTheme::Midnight) => "Medianoche",
            (Language::Es, PaperTheme::Forest) => "Bosque Nocturno",
        }
    }

    pub fn pattern_label(&self, pattern: PaperPattern) -> &'static str {
        match (self.lang, pattern) {
            (Language::Pt, PaperPattern::Ruled) => "Pautado",
            (Language::Pt, PaperPattern::Grid) => "Quadriculado",
            (Language::Pt, PaperPattern::DotGrid) => "Pontilhado",
            (Language::Pt, PaperPattern::MusicStaff) => "Partitura (Musical)",
            (Language::Pt, PaperPattern::Isometric) => "Isométrico",
            (Language::Pt, PaperPattern::Cornell) => "Método Cornell",
            (Language::Pt, PaperPattern::Blank) => "Em branco",
            (Language::En, PaperPattern::Ruled) => "Ruled",
            (Language::En, PaperPattern::Grid) => "Grid",
            (Language::En, PaperPattern::DotGrid) => "Dot Grid",
            (Language::En, PaperPattern::MusicStaff) => "Music Staff",
            (Language::En, PaperPattern::Isometric) => "Isometric",
            (Language::En, PaperPattern::Cornell) => "Cornell Method",
            (Language::En, PaperPattern::Blank) => "Blank",
            (Language::Es, PaperPattern::Ruled) => "Rayado",
            (Language::Es, PaperPattern::Grid) => "Cuadriculado",
            (Language::Es, PaperPattern::DotGrid) => "Punteado",
            (Language::Es, PaperPattern::MusicStaff) => "Pentagrama",
            (Language::Es, PaperPattern::Isometric) => "Isométrico",
            (Language::Es, PaperPattern::Cornell) => "Método Cornell",
            (Language::Es, PaperPattern::Blank) => "En blanco",
        }
    }

    pub fn menu_file(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Ficheiro",
            Language::En => "File",
            Language::Es => "Archivo",
        }
    }

    pub fn menu_edit(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Editar",
            Language::En => "Edit",
            Language::Es => "Editar",
        }
    }

    pub fn menu_settings(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Definições",
            Language::En => "Settings",
            Language::Es => "Configuración",
        }
    }

    pub fn menu_help(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Ajuda",
            Language::En => "Help",
            Language::Es => "Ayuda",
        }
    }

    pub fn new_notebook(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Novo Caderno",
            Language::En => "New Notebook",
            Language::Es => "Nuevo Cuaderno",
        }
    }

    pub fn save(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Guardar",
            Language::En => "Save",
            Language::Es => "Guardar",
        }
    }

    pub fn export_pdf(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Exportar PDF...",
            Language::En => "Export PDF...",
            Language::Es => "Exportar PDF...",
        }
    }

    pub fn back_to_shelf(&self) -> &'static str {
        match self.lang {
            Language::Pt => "← Estante",
            Language::En => "← Bookshelf",
            Language::Es => "← Estantería",
        }
    }

    pub fn bookshelf_title(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Estante de Cadernos",
            Language::En => "Notebook Shelf",
            Language::Es => "Estantería de Cuadernos",
        }
    }

    pub fn search_placeholder(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Pesquisar por nome...",
            Language::En => "Search by name...",
            Language::Es => "Buscar por nombre...",
        }
    }

    pub fn edit_order(&self) -> &'static str {
        match self.lang {
            Language::Pt => "↕ Editar Ordem",
            Language::En => "↕ Edit Order",
            Language::Es => "↕ Editar Orden",
        }
    }

    pub fn import_notebook(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Importar Caderno...",
            Language::En => "Import Notebook...",
            Language::Es => "Importar Cuaderno...",
        }
    }

    pub fn tags_label(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Etiquetas:",
            Language::En => "Tags:",
            Language::Es => "Etiquetas:",
        }
    }

    pub fn all_label(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Todos",
            Language::En => "All",
            Language::Es => "Todos",
        }
    }

    pub fn unsaved_changes(&self) -> &'static str {
        match self.lang {
            Language::Pt => "● Alterações por guardar",
            Language::En => "● Unsaved changes",
            Language::Es => "● Cambios sin guardar",
        }
    }

    pub fn saved_toast(&self) -> &'static str {
        match self.lang {
            Language::Pt => "✓ Caderno guardado",
            Language::En => "✓ Notebook saved",
            Language::Es => "✓ Cuaderno guardado",
        }
    }

    pub fn saved_short(&self) -> &'static str {
        match self.lang {
            Language::Pt => "✓ Guardado",
            Language::En => "✓ Saved",
            Language::Es => "✓ Guardado",
        }
    }

    pub fn transform(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Transformar (Ctrl+T)",
            Language::En => "Transform (Ctrl+T)",
            Language::Es => "Transformar (Ctrl+T)",
        }
    }

    pub fn undo(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Desfazer (Ctrl+Z)",
            Language::En => "Undo (Ctrl+Z)",
            Language::Es => "Deshacer (Ctrl+Z)",
        }
    }

    pub fn redo(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Refazer (Ctrl+Shift+Z)",
            Language::En => "Redo (Ctrl+Shift+Z)",
            Language::Es => "Rehacer (Ctrl+Shift+Z)",
        }
    }

    pub fn tab_write(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Escrita",
            Language::En => "Write",
            Language::Es => "Escritura",
        }
    }

    pub fn tab_selection(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Seleção",
            Language::En => "Selection",
            Language::Es => "Selección",
        }
    }

    pub fn tab_paper(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Papel & Visual",
            Language::En => "Paper & View",
            Language::Es => "Papel y Vista",
        }
    }

    pub fn tab_pages(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Páginas",
            Language::En => "Pages",
            Language::Es => "Páginas",
        }
    }

    pub fn autosave(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Guardar automaticamente (autosave)",
            Language::En => "Auto-save notebook",
            Language::Es => "Guardado automático (autosave)",
        }
    }

    pub fn shelf_appearance(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Aparência da estante:",
            Language::En => "Shelf appearance:",
            Language::Es => "Apariencia de la estantería:",
        }
    }

    pub fn language_label(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Idioma:",
            Language::En => "Language:",
            Language::Es => "Idioma:",
        }
    }

    pub fn close(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Fechar",
            Language::En => "Close",
            Language::Es => "Cerrar",
        }
    }

    pub fn insert_image(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Inserir Imagem...",
            Language::En => "Insert Image...",
            Language::Es => "Insertar Imagen...",
        }
    }

    pub fn paste_image(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Colar Imagem (Ctrl+V)",
            Language::En => "Paste Image (Ctrl+V)",
            Language::Es => "Pegar Imagen (Ctrl+V)",
        }
    }

    pub fn copy_selection(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Copiar seleção (Ctrl+C)",
            Language::En => "Copy selection (Ctrl+C)",
            Language::Es => "Copiar selección (Ctrl+C)",
        }
    }

    pub fn paste_selection(&self) -> &'static str {
        match self.lang {
            Language::Pt => "Colar (Ctrl+V)",
            Language::En => "Paste (Ctrl+V)",
            Language::Es => "Pegar (Ctrl+V)",
        }
    }
}
