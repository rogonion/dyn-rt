//! dyn-rt path-notebook module — the standard for **path-keyed locator
//! references**: a `PathRegistry<EntityMap>` whose values are locator
//! references (`{scheme, …props, locators?, kernels?}`), executed through a
//! `NotebookRuntime` (ADR 0011 ports). One crate, hexagon inside (ADR 0007):
//!
//! - `domain/`: `reference` — the reference vocabulary keys and the
//!   [`domain::PathNotebookRegistry`] port (registry of references + runtime,
//!   with default `reference_at`/`references_at`/`run_at` use cases; no
//!   application layer — the defaults live on the port)
//! - `adapters/`: `cell_ref` (`CellRefLocator` — inline-cell and fn
//!   references), `polyglot` (`PolyglotLocator` / `PolyglotKernelDispatcher`
//!   — route on the reference/cell hint arrays and port `id()`s), `composed`
//!   (`ComposedPathNotebookRuntime` — the ready-made wiring)
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings) and can embed the function
//! itself (`fn` prop as an `InlineHandler`, in-program only).

pub mod adapters;
pub mod domain;

pub use adapters::*;
pub use domain::*;
