pub mod codec;
pub mod notebook;
pub mod page;
pub mod persistence;

pub use codec::{
    NOTEBOOK_FILE_EXTENSION, decode_notebook, encode_notebook, read_notebook_file,
    write_notebook_file,
};
pub use notebook::{
    CoverStyle, GhostingConfig, MAX_NOTEBOOK_TITLE_LEN, Notebook, NotebookId, PAGE_LOGICAL_HEIGHT,
    PAGE_LOGICAL_WIDTH, PaperPattern, PaperStyle, clamp_notebook_title, normalize_tags,
};
pub use page::{
    ColorRgba, ImageId, Page, PageImage, PageLayers, PageNumber, Stroke, StrokeId, StrokePoint,
    TableElement, TableId, TextBlock, TextBlockId,
};
pub use persistence::{
    AppConfig, InMemoryNotebookStore, JsonFileNotebookStore, Language, ModelError, NotebookStore,
    PaperTheme, ShelfTheme,
};
