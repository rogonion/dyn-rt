//! dyn-rt **rust-fn** backend crate (ADR 0011 amendments 12/15): the in-program
//! Rust fn EXECUTION, split out of notebook-runtime so the core crate stays pure
//! coordination (`locate → dispatch → execute/report`). This crate provides the
//! fn PORT IMPLEMENTATIONS only — register them into the shared default runtime
//! (`ComposedNotebookRuntime::with` / `register_source` / `register_kernel`):
//!
//! - `registry` — `FnRegistry`: the shared slug → handler registry
//! - `source` — `FnSource`: OWNS the fn registry; resolves
//!   `{scheme:"fn", fn, args}` references into callable cells carrying the
//!   function pointer (`metadata.dynrt = {contract:"fn", fn, handler, args}`)
//! - `kernel` — `FnKernel`: pure execution — calls the pointer the cell carries
//!   (streams handler `outputs` via `execute_events`)
//! - `backend` — `FnBackend`: the convenience BUNDLE (FnSource + FnKernel) whose
//!   `into_runtime()` builds the one shared runtime — not a runtime itself
//! - `contents` — the `ContentsService` impl for `FnSource`: the slug registry
//!   exposed as content (save/delete/list + retrieve proxying to the source)
//!
//! The `Handler` trait / `handler()` / `fn_ref` / `fn_inline` cell-contract
//! vocabulary stays in notebook-runtime (`adapters::runtimes`), since the
//! `dynrt.handler` / `dynrt.fn` keys are part of the extended nbformat
//! contract. Re-exported here for one-import convenience.

pub mod backend;
pub mod contents;
pub mod kernel;
pub mod registry;
pub mod source;

pub use backend::FnBackend;
pub use kernel::FnKernel;
pub use registry::{FnEntry, FnError, FnRegistry};
pub use source::{FN_ID, FnSource};

pub use dyn_rt_notebook_runtime::adapters::runtimes::{
    Handler, InlineHandler, fn_inline, fn_ref, handler,
};
pub use dyn_rt_notebook_runtime::async_trait;
pub use dyn_rt_notebook_runtime::entity_map;
