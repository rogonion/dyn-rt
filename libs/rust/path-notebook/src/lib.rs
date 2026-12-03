//! dyn-rt path-notebook module — the standard for **path-keyed references**: a
//! `PathRegistry<EntityMap>` whose values are references
//! (`{scheme: "fn", fn, args}` / `{scheme: "cell", cell, …}`), executed as
//! `execute_request` frames through the jupyter-notebook-runtime server to a
//! kernel (ADR 0013, amended by ADR 0018 amendment 3 — the absorbed
//! Locator/KernelDispatcher/NotebookRuntime core is gone). One crate, hexagon
//! inside (ADR 0007):
//!
//! - `domain/`, split by ROLE mirroring jupyter-notebook-runtime (ADR 0018):
//!   `reference` — the shared vocabulary (reference keys, schemes, the
//!   [`domain::PathNotebookError`] enum); `client` — the
//!   [`domain::ReferenceExecutor`] port (one reference → one frame round trip);
//!   `server` — the [`domain::PathNotebookRegistry`] port (registry of
//!   references + executor, with default `reference_at`/`references_at`/
//!   `run_at` use cases; no application layer — the defaults live on the
//!   port); `kernel` — the reference → `execute_request` frame mapping the
//!   kernel answers
//! - `adapters/`, split by role as well: `client/` — the executor seam with
//!   two doors: `ChannelReferenceExecutor` (REMOTE: references as frames over
//!   a client channel through a server to a kernel) and
//!   `LocalReferenceExecutor` (LOCAL: direct in-process fn-registry calls, no
//!   frames — the same handlers, no server); `server/` —
//!   `ComposedPathNotebookRuntime`, the ready-made registry + executor wiring
//!   (`with_channel` for remote, `with_local` for local)
//!
//! Registry values are references, not notebooks: a reference is portable
//! (wire-safe when it carries only strings). This is how dyn-rt modules embed
//! "notebook-backed hooks" at JSONPaths — schema validators/converters,
//! metadatamodel field/group hooks, UI event handlers: each registers a
//! reference at a path pattern; execution goes through the server.

pub mod adapters;
pub mod domain;

pub use adapters::{ChannelReferenceExecutor, ComposedPathNotebookRuntime, LocalReferenceExecutor};
pub use domain::{
    PathNotebookError, PathNotebookRegistry, REF_ARGS, REF_CELL, REF_FN, REF_NOTEBOOK,
    REFERENCE_SCHEME, ReferenceExecutor, SCHEME_CELL, SCHEME_FN, reference_request,
};
