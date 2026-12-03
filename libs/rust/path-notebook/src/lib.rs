//! dyn-rt path-notebook module — the standard for **path-keyed references**: a
//! `PathRegistry<EntityMap>` whose values are references
//! (`{scheme: "fn", fn, args}` / `{scheme: "cell", cell, …}`), executed as
//! `execute_request` frames through the jupyter-notebook-runtime server to a
//! kernel (ADR 0013, amended by ADR 0018 amendment 3 — the absorbed
//! Locator/KernelDispatcher/NotebookRuntime core is gone). One crate, hexagon
//! inside (ADR 0007):
//!
//! - `domain/`: `reference` — the reference vocabulary keys, the
//!   [`domain::ReferenceExecutor`] port (one reference → one frame round trip),
//!   and the [`domain::PathNotebookRegistry`] port (registry of references +
//!   executor, with default `reference_at`/`references_at`/`run_at` use cases;
//!   no application layer — the defaults live on the port)
//! - `adapters/`: `channel` (`ChannelReferenceExecutor` over a client channel),
//!   `composed` (`ComposedPathNotebookRuntime` — the ready-made wiring)
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings). This is how dyn-rt modules embed
//! "notebook-backed hooks" at JSONPaths — schema validators/converters,
//! metadatamodel field/group hooks, UI event handlers: each registers a
//! reference at a path pattern; execution goes through the server.

pub mod adapters;
pub mod domain;

pub use adapters::*;
pub use domain::*;
