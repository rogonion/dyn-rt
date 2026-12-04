//! Adapters for the notebook-runtime module (ADR 0011), organized by the port they
//! implement: `sources/` (SourceService impls — the fn source is in `dyn-rt-rust-fn`), `contexts/`
//! (Context impls), `runtimes/` (the default registry runtime + testkit mocks), `sinks/`
//! (EventSink impls — the streaming channel);
//! the rest stays flat here — `nbformat` is the general-purpose
//! official-schema validation + JSON↔reflect bridge (behind `file-store`),
//! `block_on` is a std-only driver for the ports' boxed futures.

pub mod block_on;
pub mod contexts;
pub mod hooks;
pub mod keys;
pub mod kind;
#[cfg(feature = "file-store")]
pub mod nbformat;
pub mod run;
pub mod runtimes;
pub mod sinks;
pub mod sources;
