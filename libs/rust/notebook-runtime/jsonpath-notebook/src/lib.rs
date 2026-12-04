//! dyn-rt jsonpath-notebook module — the **path-keyed contents service**: a
//! `PathRegistry<EntityMap>` of source references (`{scheme, …props,
//! sources?, kernels?}`) keyed by JSONPath patterns, retrieved + executed
//! through a `NotebookRuntime` (ADR 0011 ports). One crate, hexagon inside
//! (ADR 0007):
//!
//! - `domain/`, organized BY PORT: `reference` — the shared reference
//!   vocabulary keys; `registry` — the single [`domain::PathContentsService`]
//!   port (the contents store + runtime, with default use cases
//!   `references_at`/`reference_at`/`cell_at`/`run_at`; no application layer
//!   — the defaults live on the port)
//! - `adapters/`, organized BY THE PORT THEY IMPLEMENT: `sources/`
//!   (`CellRefSource` — inline-cell and fn references), `registry/`
//!   (`ComposedPathContentsService` — the ready-made wiring). jsonpath-notebook
//!   registers NO router of its own: hint routing (`sources`/`kernels`
//!   arrays, scheme, tags, capabilities) lives in notebook-runtime's one
//!   default runtime, `ComposedNotebookRuntime`, which the contents adapter
//!   holds and exposes via `PathContentsService::runtime()`
//!   (ADR 0011 amendment 11).
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings) and can embed the function
//! itself (`fn` prop as an `InlineHandler`, in-program only).

pub mod adapters;
pub mod domain;

pub use adapters::{CELL_REF_ID, CellRefSource, ComposedPathContentsService};
pub use domain::{
    PathContentsService, REFERENCE_KERNELS, REFERENCE_SCHEME, REFERENCE_SOURCES, SCHEME_CELL,
    SCHEME_FN,
};
