//! Adapters, organized BY THE PORT THEY IMPLEMENT: `sources/`
//! (`CellRefSource` — notebook-runtime's `SourceService` port) and `registry/`
//! (`ComposedContentsService` — the `ContentsService` port). There is
//! NO router adapter here: routing on the reference/cell hint arrays lives in
//! notebook-runtime's one default runtime, `ComposedNotebookRuntime` (ADR
//! 0011 amendment 11), which each `ComposedContentsService` holds and
//! exposes via `ContentsService::runtime()`. Re-exported flat.

pub mod registry;
pub mod sources;

pub use registry::*;
pub use sources::*;
