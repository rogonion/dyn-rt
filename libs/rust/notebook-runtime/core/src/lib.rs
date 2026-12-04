//! dyn-rt notebook-runtime module (ADR 0011): the execution runtime for
//! nbformat notebooks over the dynamic layer. Domain ports: `SourceService` (the
//! notebook store: nbformat at the file boundary), `KernelDispatcher` (the
//! registry that resolves each cell to a concrete kernel, then executes it),
//! `Context` (dispatcher-provided capabilities/lineage/hooks), plus
//! `NotebookCellExecutor` (executes exactly ONE located cell) and the
//! `NotebookRuntime` PROVIDER port (exposes/overrides references to the
//! three ports; default `run` = `locate → cell_executor.execute_cell`).
//! There is no application layer — the reference composition
//! (`ComposedNotebookRuntime`) lives in `adapters::runtimes`. The
//! dispatcher-provided `Context` carries host capabilities, lineage
//! (`dynrt:*` keys) and the hooks (`dynrt:hooks`), which the dispatcher
//! adapters drive themselves. Script vs callable semantics live purely in
//! the dispatcher adapters (the callable mode is the notebook-metadata
//! extension, like magics: `metadata.dynrt` carries `contract`/`fn`/`args`).
//! No executor, no schema/manipulation imports; wire JSON is an adapter
//! concern (`adapters::nbformat`, behind `file-store`).

pub mod adapters;
pub mod domain;

// re-exported so integration tests/examples can write `#[async_trait(?Send)]`
// impls against the port traits without their own dependency entry
pub use async_trait::async_trait;
pub use domain::*;
// the entity_map! constructor macro lives with EntityMap in dyn-rt-reflect
pub use dyn_rt_reflect::entity_map;
