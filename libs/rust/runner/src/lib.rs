//! dyn-rt runner module (ADR 0011): an execution substrate over the
//! dynamic layer. The `Runner` (application) is a dumb middleman over two
//! domain ports — `Locator` and `Kernel` — executing exactly ONE cell per
//! `run` call (`locate → next_context → execute`), with the kernel-provided
//! `Context` carrying host capabilities, lineage (`dynrt:*` keys) and the
//! hooks (`dynrt:hooks`). Script vs callable semantics live purely in the
//! kernel adapters; the core just moves entities around. No executor, no
//! schema/manipulation imports; wire JSON is an adapter concern
//! (`adapters::nbformat`, behind `file-store`).

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::{
    Runner, ScopedContext, execute_cell, hook_cell, hooks_entity, hooks_from,
    is_capability_not_found, set_dynrt, with_args,
};
pub use domain::*;
