//! Adapters, organized BY THE PORT THEY IMPLEMENT: `contents/`
//! (`ComposedPathContentsService` — the `PathContentsService` port, which also
//! implements the core `ContentsService`). jsonpath-notebook provides NO
//! source or kernel of its own and NO router adapter: routing lives in
//! notebook-runtime's one default runtime, `ComposedNotebookRuntime`, which
//! each `ComposedPathContentsService` holds and exposes via
//! `PathContentsService::runtime()` (ADR 0011 amendments 11/19). Re-exported flat.

pub mod contents;

pub use contents::*;
