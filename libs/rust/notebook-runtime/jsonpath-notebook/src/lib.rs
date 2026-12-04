//! dyn-rt jsonpath-notebook module — the standard for **path-keyed locator
//! references**: a `PathRegistry<EntityMap>` whose values are locator
//! references (`{scheme, …props, locators?, kernels?}`), executed through a
//! `NotebookRuntime` (ADR 0011 ports). One crate, hexagon inside (ADR 0007):
//!
//! - `domain/`, organized BY PORT: `reference` — the shared reference
//!   vocabulary keys; `registry` — the single [`domain::PathNotebookRegistry`]
//!   port (registry of references + runtime, with default
//!   `reference_at`/`references_at`/`run_at` use cases; no application layer —
//!   the defaults live on the port)
//! - `adapters/`, organized BY THE PORT THEY IMPLEMENT: `locators/`
//!   (`CellRefLocator` — inline-cell and fn references), `registry/`
//!   (`ComposedPathNotebookRuntime` — the ready-made wiring). jsonpath-notebook
//!   registers NO router of its own: hint routing (`locators`/`kernels`
//!   arrays, scheme, tags, capabilities) lives in notebook-runtime's one
//!   default runtime, `ComposedNotebookRuntime`, which the registry adapter
//!   holds and exposes via `PathNotebookRegistry::runtime()`
//!   (ADR 0011 amendment 11).
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings) and can embed the function
//! itself (`fn` prop as an `InlineHandler`, in-program only).

pub mod adapters;
pub mod domain;

pub use adapters::{CELL_REF_ID, CellRefLocator, ComposedPathNotebookRuntime};
pub use domain::{
    PathNotebookRegistry, REFERENCE_KERNELS, REFERENCE_LOCATORS, REFERENCE_SCHEME, SCHEME_CELL,
    SCHEME_FN,
};
