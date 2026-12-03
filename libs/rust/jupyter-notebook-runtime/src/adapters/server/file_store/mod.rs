//! The fn/notebook-file-specific server adapters (feature `file-store`):
//! `nbformat` — the official nbformat v4 JSON Schema assets + validation and
//! the JSON↔reflect bridge. (The `NotebookFileStoreLocator` adapter is
//! deleted with the absorbed execution core; documents are served through the
//! `ContentsService` seam instead.)

pub mod nbformat;
