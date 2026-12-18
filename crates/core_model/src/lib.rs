pub mod notebook;
pub mod page;
pub mod persistence;

pub use notebook::{CoverStyle, GhostingConfig, Notebook, NotebookId, PaperPattern, PaperStyle};
pub use page::{
    ColorRgba, Page, PageLayers, PageNumber, Stroke, StrokeId, StrokePoint, TextBlock, TextBlockId,
};
pub use persistence::{
    AppConfig, InMemoryNotebookStore, JsonFileNotebookStore, ModelError, NotebookStore,
};
