use std::path::Path;
use std::sync::Arc;

use core_model::{
    CoverStyle, ModelError, Notebook, NotebookId, NotebookStore, PageNumber, PaperPattern,
    PaperStyle, clamp_notebook_title, normalize_tags, read_notebook_file, write_notebook_file,
};

use crate::notebook_vm::NotebookViewModel;

/// Resumo leve de um caderno para exibição na estante (Bookshelf).
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookSummary {
    pub id: NotebookId,
    pub title: String,
    pub description: String,
    pub group: Option<String>,
    pub tags: Vec<String>,
    pub cover: CoverStyle,
    pub last_edited_page: PageNumber,
    pub page_count: usize,
    pub paper_pattern: PaperPattern,
}

impl From<&Notebook> for NotebookSummary {
    fn from(nb: &Notebook) -> Self {
        let mut tags = nb.tags.clone();
        if tags.is_empty() {
            if let Some(g) = &nb.group {
                tags = normalize_tags(vec![g.clone()]);
            }
        }
        Self {
            id: nb.id.clone(),
            title: nb.title.clone(),
            description: nb.description.clone(),
            group: tags.first().cloned(),
            tags,
            cover: nb.cover.clone(),
            last_edited_page: nb.last_edited_page,
            page_count: nb.page_count(),
            paper_pattern: nb.paper_style.pattern,
        }
    }
}

/// Intenções/comandos da View para a estante de cadernos.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryCommand {
    Reload,
    CreateNotebook {
        title: String,
        group: Option<String>,
        tags: Vec<String>,
        cover: CoverStyle,
        paper_pattern: PaperPattern,
        paper_age: f32,
    },
    UpdateCover {
        id: NotebookId,
        cover: CoverStyle,
    },
    UpdateNotebookMeta {
        id: NotebookId,
        title: String,
        group: Option<String>,
        tags: Vec<String>,
        cover: CoverStyle,
    },
    UpdateNotebookInfo {
        id: NotebookId,
        description: String,
    },
    DeleteNotebook {
        id: NotebookId,
    },
    MoveNotebook {
        id: NotebookId,
        delta: isize,
    },
}

/// ViewModel da estante de cadernos.
pub struct LibraryViewModel {
    store: Arc<dyn NotebookStore>,
    notebooks: Vec<Notebook>,
    next_id_seq: u64,
    pub search_query: String,
    pub group_filter: Option<String>,
    pub reorder_mode: bool,
}

impl LibraryViewModel {
    pub fn new(store: Arc<dyn NotebookStore>) -> Result<Self, ModelError> {
        let mut notebooks = store.load_all()?;
        for nb in &mut notebooks {
            nb.migrate_legacy_group_to_tags();
        }
        let next_id_seq = notebooks
            .iter()
            .filter_map(|n| n.id.0.strip_prefix("nb-")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        Ok(Self {
            store,
            notebooks,
            next_id_seq,
            search_query: String::new(),
            group_filter: None,
            reorder_mode: false,
        })
    }

    fn resolve_tags(group: Option<String>, mut tags: Vec<String>) -> Vec<String> {
        if tags.is_empty() {
            if let Some(g) = group {
                tags.push(g);
            }
        }
        normalize_tags(tags)
    }

    pub fn groups(&self) -> Vec<String> {
        let mut set: Vec<String> = self
            .notebooks
            .iter()
            .flat_map(|n| n.tags.iter().cloned())
            .collect();
        set.sort();
        set.dedup();
        set
    }

    pub fn summaries(&self) -> Vec<NotebookSummary> {
        self.notebooks.iter().map(NotebookSummary::from).collect()
    }

    /// Retorna cadernos filtrados pela barra de pesquisa e pela etiqueta ativa.
    pub fn filtered_summaries(&self) -> Vec<NotebookSummary> {
        let query = self.search_query.trim().to_lowercase();
        self.notebooks
            .iter()
            .filter(|n| {
                let matches_query = query.is_empty() || n.title.to_lowercase().contains(&query);
                let matches_group = match &self.group_filter {
                    None => true,
                    Some(g) => n.tags.iter().any(|t| t.eq_ignore_ascii_case(g)),
                };
                matches_query && matches_group
            })
            .map(NotebookSummary::from)
            .collect()
    }

    pub fn dispatch(&mut self, cmd: LibraryCommand) -> Result<(), ModelError> {
        match cmd {
            LibraryCommand::Reload => {
                let mut notebooks = self.store.load_all()?;
                for nb in &mut notebooks {
                    nb.migrate_legacy_group_to_tags();
                }
                self.notebooks = notebooks;
            }
            LibraryCommand::CreateNotebook {
                title,
                group,
                tags,
                cover,
                paper_pattern,
                paper_age,
            } => {
                let id = NotebookId::new(format!("nb-{}", self.next_id_seq));
                self.next_id_seq += 1;
                let mut nb = Notebook::new(id, clamp_notebook_title(&title), cover);
                let resolved = Self::resolve_tags(group, tags);
                nb.group = resolved.first().cloned();
                nb.tags = resolved;
                nb.paper_style = PaperStyle::with_pattern_and_age(paper_pattern, paper_age);
                self.store.save(&nb)?;
                self.notebooks.push(nb);
                let ids: Vec<NotebookId> = self.notebooks.iter().map(|n| n.id.clone()).collect();
                self.store.save_order(&ids)?;
            }
            LibraryCommand::UpdateCover { id, cover } => {
                if let Some(nb) = self.notebooks.iter_mut().find(|n| n.id == id) {
                    nb.cover = cover;
                    self.store.save(nb)?;
                } else {
                    return Err(ModelError::NotFound(id));
                }
            }
            LibraryCommand::UpdateNotebookMeta {
                id,
                title,
                group,
                tags,
                cover,
            } => {
                if let Some(nb) = self.notebooks.iter_mut().find(|n| n.id == id) {
                    nb.title = clamp_notebook_title(&title);
                    let resolved = Self::resolve_tags(group, tags);
                    nb.group = resolved.first().cloned();
                    nb.tags = resolved;
                    nb.cover = cover;
                    self.store.save(nb)?;
                } else {
                    return Err(ModelError::NotFound(id));
                }
            }
            LibraryCommand::UpdateNotebookInfo { id, description } => {
                if let Some(nb) = self.notebooks.iter_mut().find(|n| n.id == id) {
                    nb.description = description;
                    self.store.save(nb)?;
                } else {
                    return Err(ModelError::NotFound(id));
                }
            }
            LibraryCommand::DeleteNotebook { id } => {
                self.store.delete(&id)?;
                self.notebooks.retain(|n| n.id != id);
                let ids: Vec<NotebookId> = self.notebooks.iter().map(|n| n.id.clone()).collect();
                self.store.save_order(&ids)?;
            }
            LibraryCommand::MoveNotebook { id, delta } => {
                if let Some(idx) = self.notebooks.iter().position(|n| n.id == id) {
                    let target = (idx as isize + delta)
                        .clamp(0, (self.notebooks.len().saturating_sub(1)) as isize)
                        as usize;
                    if target != idx {
                        let nb = self.notebooks.remove(idx);
                        self.notebooks.insert(target, nb);
                        let ids: Vec<NotebookId> =
                            self.notebooks.iter().map(|n| n.id.clone()).collect();
                        self.store.save_order(&ids)?;
                    }
                } else {
                    return Err(ModelError::NotFound(id));
                }
            }
        }
        Ok(())
    }

    /// Abre um caderno diretamente na última página editada e inicia a animação de abertura.
    pub fn open_notebook(&self, id: &NotebookId) -> Result<NotebookViewModel, ModelError> {
        self.open_notebook_with_animation(id, true)
    }

    pub fn open_notebook_with_animation(
        &self,
        id: &NotebookId,
        animate_open: bool,
    ) -> Result<NotebookViewModel, ModelError> {
        let nb = self
            .notebooks
            .iter()
            .find(|n| &n.id == id)
            .cloned()
            .ok_or_else(|| ModelError::NotFound(id.clone()))?;
        Ok(NotebookViewModel::open_with_animation(
            nb,
            Arc::clone(&self.store),
            animate_open,
        ))
    }

    /// Sincroniza alterações vindas do `NotebookViewModel` na lista em memória da estante.
    pub fn sync_notebook(&mut self, updated: Notebook) {
        if let Some(existing) = self.notebooks.iter_mut().find(|n| n.id == updated.id) {
            *existing = updated;
        }
    }

    /// Acesso somente-leitura a um caderno completo (usado na exportação para PDF).
    pub fn notebook(&self, id: &NotebookId) -> Option<&Notebook> {
        self.notebooks.iter().find(|n| &n.id == id)
    }

    /// Exporta um caderno para um ficheiro portátil `.cdnb`.
    pub fn export_notebook_to_path(&self, id: &NotebookId, path: &Path) -> Result<(), ModelError> {
        let nb = self
            .notebook(id)
            .ok_or_else(|| ModelError::NotFound(id.clone()))?;
        write_notebook_file(path, nb)
    }

    /// Importa um caderno a partir de um ficheiro portátil (`.cdnb` ou JSON legado).
    pub fn import_notebook_from_path(&mut self, path: &Path) -> Result<NotebookId, ModelError> {
        let nb = read_notebook_file(path)?;
        self.import_notebook(nb)
    }

    /// Adiciona um caderno importado à estante, atribuindo um novo ID se houver colisão.
    pub fn import_notebook(&mut self, mut notebook: Notebook) -> Result<NotebookId, ModelError> {
        if let Some(num) = notebook
            .id
            .0
            .strip_prefix("nb-")
            .and_then(|s| s.parse::<u64>().ok())
        {
            self.next_id_seq = self.next_id_seq.max(num + 1);
        }
        if self.notebooks.iter().any(|n| n.id == notebook.id) {
            notebook.id = NotebookId::new(format!("nb-{}", self.next_id_seq));
            self.next_id_seq += 1;
        }
        if notebook.pages.is_empty() {
            notebook.pages = Notebook::new(
                notebook.id.clone(),
                notebook.title.clone(),
                notebook.cover.clone(),
            )
            .pages;
            notebook.last_edited_page = PageNumber::new(1).expect("1 is non-zero");
        }
        notebook.ensure_pair_for_page(notebook.last_edited_page);
        self.store.save(&notebook)?;
        self.notebooks.push(notebook.clone());
        let ids: Vec<NotebookId> = self.notebooks.iter().map(|n| n.id.clone()).collect();
        self.store.save_order(&ids)?;
        Ok(notebook.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_model::{ColorRgba, InMemoryNotebookStore};

    #[test]
    fn library_creates_updates_cover_and_deletes_notebook() {
        let store = Arc::new(InMemoryNotebookStore::default());
        let mut lib = LibraryViewModel::new(store).unwrap();

        lib.dispatch(LibraryCommand::CreateNotebook {
            title: "Meu Caderno".into(),
            group: Some("Estudos".into()),
            tags: vec!["Estudos".into(), "Rust".into()],
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(10, 20, 30),
            },
            paper_pattern: PaperPattern::Grid,
            paper_age: 0.2,
        })
        .unwrap();

        let summaries = lib.summaries();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].paper_pattern, PaperPattern::Grid);
        assert_eq!(summaries[0].group.as_deref(), Some("Estudos"));
        assert_eq!(summaries[0].tags, vec!["Estudos", "Rust"]);
        let id = summaries[0].id.clone();

        let new_cover = CoverStyle::SolidColor {
            color: ColorRgba::rgb(200, 100, 50),
        };
        lib.dispatch(LibraryCommand::UpdateCover {
            id: id.clone(),
            cover: new_cover.clone(),
        })
        .unwrap();
        assert_eq!(lib.summaries()[0].cover, new_cover);

        lib.dispatch(LibraryCommand::DeleteNotebook { id }).unwrap();
        assert!(lib.summaries().is_empty());
    }

    #[test]
    fn library_filters_by_name_and_reorders_notebooks() {
        let store = Arc::new(InMemoryNotebookStore::default());
        let mut lib = LibraryViewModel::new(store).unwrap();

        for title in ["Cálculo", "Diário", "Álgebra"] {
            lib.dispatch(LibraryCommand::CreateNotebook {
                title: title.into(),
                group: if title == "Diário" {
                    Some("Pessoal".into())
                } else {
                    Some("Matemática".into())
                },
                tags: Vec::new(),
                cover: CoverStyle::default(),
                paper_pattern: PaperPattern::Ruled,
                paper_age: 0.5,
            })
            .unwrap();
        }

        lib.group_filter = Some("Matemática".into());
        assert_eq!(lib.filtered_summaries().len(), 2);
        lib.group_filter = None;

        lib.search_query = "diá".into();
        let filtered = lib.filtered_summaries();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, "Diário");

        lib.search_query.clear();
        let algebra_id = lib.summaries()[2].id.clone();
        lib.dispatch(LibraryCommand::MoveNotebook {
            id: algebra_id.clone(),
            delta: -2,
        })
        .unwrap();
        assert_eq!(lib.summaries()[0].title, "Álgebra");

        lib.dispatch(LibraryCommand::UpdateNotebookMeta {
            id: algebra_id,
            title: "Álgebra Linear".into(),
            group: Some("Rascunhos".into()),
            tags: vec!["Rascunhos".into(), "Matemática".into()],
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(90, 40, 120),
            },
        })
        .unwrap();
        assert_eq!(lib.summaries()[0].title, "Álgebra Linear");
        assert_eq!(lib.summaries()[0].group.as_deref(), Some("Rascunhos"));
        assert_eq!(lib.summaries()[0].tags, vec!["Rascunhos", "Matemática"]);
    }

    #[test]
    fn library_exports_and_imports_notebooks_with_unique_ids() {
        let store = Arc::new(InMemoryNotebookStore::default());
        let mut lib = LibraryViewModel::new(store).unwrap();
        lib.dispatch(LibraryCommand::CreateNotebook {
            title: "Partilha".into(),
            group: None,
            tags: Vec::new(),
            cover: CoverStyle::default(),
            paper_pattern: PaperPattern::Grid,
            paper_age: 0.3,
        })
        .unwrap();
        let original = lib.summaries()[0].clone();
        let path =
            std::env::temp_dir().join(format!("caderno_import_export_{}.cdnb", std::process::id()));
        lib.export_notebook_to_path(&original.id, &path).unwrap();

        let imported_id = lib.import_notebook_from_path(&path).unwrap();
        assert_ne!(imported_id, original.id);
        assert_eq!(lib.summaries().len(), 2);
        assert_eq!(
            lib.notebook(&imported_id).unwrap().paper_style.pattern,
            PaperPattern::Grid
        );

        let store2 = Arc::new(InMemoryNotebookStore::default());
        let mut lib2 = LibraryViewModel::new(store2).unwrap();
        let id2 = lib2.import_notebook_from_path(&path).unwrap();
        assert_eq!(lib2.notebook(&id2).unwrap().title, "Partilha");
        let _ = std::fs::remove_file(path);
    }
}
