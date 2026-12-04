//! Adapters for the notebook-runtime module (ADR 0011), organized by the port they
//! implement: `sources/` (SourceService impls + the default `SourceRegistry` — the fn
//! source is in `dyn-rt-rust-fn`), `contents/` (ContentsService impls + the default
//! `ContentsRegistry`/`ProxyContents`), `dispatchers/` (the default `KernelRegistry`
//! — the KernelDispatcher proxy), `contexts/` (Context impls), `runtimes/` (the
//! default `ComposedNotebookRuntime` composing the three registries + testkit
//! mocks), `sinks/` (EventSink impls — the streaming channel);
//! the rest stays flat here — `nbformat` is the general-purpose
//! official-schema validation + JSON↔reflect bridge (behind `file-store`),
//! `block_on` is a std-only driver for the ports' boxed futures,
//! `hints` is the routing-hint stamping shared by registries and sources.

pub mod block_on;
pub mod contents;
pub mod contexts;
pub mod dispatchers;
pub mod hints;
pub mod hooks;
pub mod keys;
pub mod kind;
#[cfg(feature = "file-store")]
pub mod nbformat;
pub mod run;
pub mod runtimes;
pub mod sinks;
pub mod sources;
