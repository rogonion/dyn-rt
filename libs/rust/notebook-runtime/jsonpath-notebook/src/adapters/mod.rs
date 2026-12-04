//! Adapters, organized BY THE PORT THEY IMPLEMENT: `sources/`
//! (`CellRefSource` — notebook-runtime's `SourceService` port) and `registry/`
//! (`ComposedPathContentsService` — the `PathContentsService` port). There is
//! NO router adapter here: routing on the reference/cell hint arrays lives in
//! notebook-runtime's one default runtime, `ComposedNotebookRuntime` (ADR
//! 0011 amendment 11), which each `ComposedPathContentsService` holds and
//! exposes via `PathContentsService::runtime()`. Re-exported flat.

pub mod registry;
pub mod sources;

pub use registry::*;
pub use sources::*;
