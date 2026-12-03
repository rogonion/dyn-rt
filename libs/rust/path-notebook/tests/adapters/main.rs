//! Data-driven suite for the path-notebook ADAPTERS layer (ADR 0004/0009):
//! tests/adapters/ mirrors the src/adapters/ ROLE folders — `client/`
//! (ChannelReferenceExecutor over a mock client channel) and `server/`
//! (ComposedPathNotebookRuntime over a real ComposedServer).

pub mod client;
pub mod server;
