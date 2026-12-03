//! Domain-layer suite for path-notebook (ADR 0004/0009): tests mirror the
//! `src/domain/` ROLE folders — `reference` (vocabulary keys + error enum),
//! `client` (the `ReferenceExecutor` port contract via a mock),
//! `kernel` (the reference → `execute_request` frame mapping), and `server`
//! (the `PathNotebookRegistry` port's default use cases).

pub mod client;
pub mod kernel;
pub mod reference;
pub mod server;
