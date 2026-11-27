//! dyn-rt notebook-runtime module (ADR 0011): the execution runtime for
//! nbformat notebooks over the dynamic layer. The `NotebookRuntime`
//! (application) is a dumb middleman over two domain ports — `Locator` (the
//! notebook store: nbformat at the file boundary) and `Kernel` (the executor,
//! itself its registry) — executing exactly ONE cell per `run` call:
//! `locate → kernel.prepare(cell) → kernel.execute(cell, ctx)`. The
//! kernel-provided `Context` carries host capabilities, lineage (`dynrt:*`
//! keys) and the hooks (`dynrt:hooks`), which the kernel adapters drive
//! themselves. Script vs callable semantics live purely in the kernel
//! adapters (the callable mode is the notebook-metadata extension, like
//! magics: `metadata.dynrt` carries `contract`/`fn`/`args`). No executor, no
//! schema/manipulation imports; wire JSON is an adapter concern
//! (`adapters::nbformat`, behind `file-store`).

pub mod adapters;
pub mod application;
pub mod domain;

// re-exported so integration tests/examples can write `#[async_trait(?Send)]`
// impls against the port traits without their own dependency entry
pub use application::{NotebookRuntime, execute_cell, with_args};
pub use async_trait::async_trait;
pub use domain::*;
