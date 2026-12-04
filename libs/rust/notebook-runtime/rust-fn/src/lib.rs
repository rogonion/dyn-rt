//! dyn-rt **rust-fn** backend crate (ADR 0011 amendment 12): the in-program Rust
//! fn runtime, split out of notebook-runtime so the core crate stays pure
//! coordination (`locate → dispatch → execute/report`). This crate provides
//! the fn PORT IMPLEMENTATIONS only — register them into the shared default
//! runtime (`ComposedNotebookRuntime::with` / `register_locator` /
//! `register_kernel`):
//!
//! - `locator` — `FnLocator`: resolves `{scheme:"fn", fn, args}` references
//!   into callable cells (`metadata.dynrt = {contract:"fn", fn|handler, args}`)
//! - `kernel` — `FnKernel`: the `KernelDispatcher` serving the `callable`
//!   kind from an fn slug registry (streams handler `outputs` via
//!   `execute_events`)
//! - `runtime` — `FnRuntime`: the convenience bundle (FnLocator + FnKernel)
//!   with `into_runtime()`
//!
//! The `Handler` trait / `handler()` / `fn_ref` / `fn_inline` cell-contract
//! vocabulary stays in notebook-runtime (`adapters::runtimes`), since the
//! `dynrt.handler` / `dynrt.fn` keys are part of the extended nbformat
//! contract. Re-exported here for one-import convenience.

pub mod kernel;
pub mod locator;
pub mod runtime;

pub use kernel::{FnEntry, FnError, FnKernel};
pub use locator::{FN_ID, FnLocator};
pub use runtime::FnRuntime;

pub use dyn_rt_notebook_runtime::adapters::runtimes::{
    Handler, InlineHandler, fn_inline, fn_ref, handler,
};
pub use dyn_rt_notebook_runtime::async_trait;
pub use dyn_rt_notebook_runtime::entity_map;
