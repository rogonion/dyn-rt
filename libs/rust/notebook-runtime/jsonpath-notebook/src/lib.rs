//! dyn-rt jsonpath-notebook module — the **path-keyed contents service**: a
//! `PathRegistry<EntityMap>` of source references (`{scheme, …props,
//! sources?, contents?, kernels?}`) keyed by JSONPath patterns, retrieved +
//! executed through a `NotebookRuntime` (ADR 0011 ports, ADR 0013). One
//! crate, hexagon inside (ADR 0007):
//!
//! - `domain/`, organized BY PORT: `reference` — the shared reference
//!   vocabulary keys; `contents` — the single [`domain::PathContentsService`]
//!   port, which EXTENDS the core `ContentsService` port (the curated contents
//!   store + the runtime, with default use cases `references_at` /
//!   `reference_at` / `cell_at` / `run_at`; no application layer — the defaults
//!   live on the port)
//! - `adapters/`, organized BY THE PORT THEY IMPLEMENT: `contents/`
//!   (`ComposedPathContentsService` — the ready-made wiring). jsonpath-notebook
//!   provides NO source, NO kernel, and NO router of its own: `new(source,
//!   kernel)` takes ANY `SourceService` + `Kernel` (e.g. the rust-fn crate's
//!   `FnSource` + `FnKernel`, or a remote source + remote kernel) and registers
//!   them into notebook-runtime's one default runtime, `ComposedNotebookRuntime`,
//!   which the contents adapter holds and exposes via
//!   `PathContentsService::runtime()` (ADR 0011 amendments 11/19).
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings) and can embed the function
//! itself (`fn` prop as an `InlineHandler`, in-program only).

pub mod adapters;
pub mod domain;

pub use adapters::ComposedPathContentsService;
pub use domain::{
    PathContentsService, REFERENCE_KERNELS, REFERENCE_SCHEME, REFERENCE_SOURCES, SCHEME_CELL,
    SCHEME_FN,
};
