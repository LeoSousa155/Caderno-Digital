pub mod ghosting;
pub mod library_vm;
pub mod notebook_vm;

pub use ghosting::{GhostingLayerData, GhostingResolver};
pub use library_vm::{LibraryCommand, LibraryViewModel, NotebookSummary};
pub use notebook_vm::{
    generate_shape_points, is_arrow_stroke, point_in_polygon, smooth_stroke_points,
    BookAnimationState, ClipboardContent, EraserMode, NotebookCommand, NotebookViewModel,
    PageTurnDirection, SelectionState, ShapeKind, ToolKind,
};
