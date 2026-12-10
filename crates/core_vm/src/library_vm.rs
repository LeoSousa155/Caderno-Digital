use std::sync::Arc;

use core_model::{
    CoverStyle, ModelError, Notebook, NotebookId, NotebookStore, PageNumber, PaperPattern,
    PaperStyle,
};

use crate::notebook_vm::NotebookViewModel;

/// Resumo leve de um caderno para exibição na estante (Bookshelf).
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookSummary {
    pub id: NotebookId,
    pub title: String,
    pub description: String,
    pub cover: CoverStyle,
    pub last_edited_page: PageNumber,
    pub page_count: usize,
    pub paper_pattern: PaperPattern,
}

impl From<&Notebook> for NotebookSummary {
    fn from(nb: &Notebook) -> Self {
        Self {
            id: nb.id.clone(),
            title: nb.title.clone(),
            description: nb.description.clone(),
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
    pub reorder_mode: bool,
}

impl LibraryViewModel {
    pub fn new(store: Arc<dyn NotebookStore>) -> Result<Self, ModelError> {
        let notebooks = store.load_all()?;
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
            reorder_mode: false,
        })
    }

    pub fn summaries(&self) -> Vec<NotebookSummary> {
        self.notebooks.iter().map(NotebookSummary::from).collect()
    }

    /// Retorna cadernos filtrados pela barra de pesquisa por nome (case-insensitive).
    pub fn filtered_summaries(&self) -> Vec<NotebookSummary> {
        let query = self.search_query.trim().to_lowercase();
        if query.is_empty() {
            return self.summaries();
        }
        self.notebooks
            .iter()
            .filter(|n| n.title.to_lowercase().contains(&query))
            .map(NotebookSummary::from)
            .collect()
    }

    pub fn dispatch(&mut self, cmd: LibraryCommand) -> Result<(), ModelError> {
        match cmd {
            LibraryCommand::Reload => {
                self.notebooks = self.store.load_all()?;
            }
            LibraryCommand::CreateNotebook {
                title,
                cover,
                paper_pattern,
                paper_age,
            } => {
                let id = NotebookId::new(format!("nb-{}", self.next_id_seq));
                self.next_id_seq += 1;
                let mut nb = Notebook::new(id, title, cover);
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
            LibraryCommand::UpdateNotebookMeta { id, title, cover } => {
                if let Some(nb) = self.notebooks.iter_mut().find(|n| n.id == id) {
                    nb.title = title;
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
                cover: CoverStyle::default(),
                paper_pattern: PaperPattern::Ruled,
                paper_age: 0.5,
            })
            .unwrap();
        }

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
            cover: CoverStyle::SolidColor {
                color: ColorRgba::rgb(90, 40, 120),
            },
        })
        .unwrap();
        assert_eq!(lib.summaries()[0].title, "Álgebra Linear");
    }
}
