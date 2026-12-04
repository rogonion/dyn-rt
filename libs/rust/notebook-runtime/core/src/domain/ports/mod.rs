//! The ports (ADR 0011), ONE FILE PER PORT ROLE — each port file also owns
//! that port's base error enum (ADR 0002: one error enum per port); the
//! shared adapter-level errors stay in `super::error`. Implementations live
//! in `adapters/`, grouped by the port they implement (`sources/`,
//! `contexts/`, `kernels/`, `runtimes/`).
//!
//! The roles: [`SourceService`] finds and resolves the cell to execute;
//! [`KernelDispatcher`] is the registry that resolves each cell to a concrete
//! kernel, then executes it (dispatcher-provided [`Context`]); the
//! [`NotebookCellExecutor`] executes exactly ONE located cell; the
//! [`NotebookRuntime`] is the PROVIDER port exposing (and letting you
//! override) references to the three. There is no application layer: the
//! core is deliberately dumb, and the reference composition lives in
//! adapters. The core has no concept of hooks, streams, DAGs or budgets:
//! those are adapter policy. There is no separate finder port: resolving the
//! concrete kernel for a cell is part of `KernelDispatcher::prepare` itself,
//! and no script/callable split in the ports: the execution kind is data in
//! the cell (`metadata.dynrt.contract`), so script vs callable semantics live
//! purely in the adapter layer.
//!
//! Async without an executor dependency: `#[async_trait(?Send)]` desugars the
//! `async fn`s into boxed futures, keeping every trait dyn-compatible and the
//! domain free of any runtime. The futures are NOT `Send`: entity values are
//! plain `Box<dyn Reflect>`, and `Reflect` deliberately allows non-`Send`
//! values (e.g. `RefCell`), so the runtime is single-task. `async-trait` is a
//! std-only-underneath helper crate (a desugaring proc-macro), allowed in
//! domain per ADR 0002 (amended).

pub mod channel;
pub mod contents;
pub mod context;
pub mod dispatcher;
pub mod executor;
pub mod kernel;
pub mod runtime;
pub mod source;

pub use channel::*;
pub use contents::*;
pub use context::*;
pub use dispatcher::*;
pub use executor::*;
pub use kernel::*;
pub use runtime::*;
pub use source::*;
