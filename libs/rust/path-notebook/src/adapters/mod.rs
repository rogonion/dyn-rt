//! Adapters, split by ROLE mirroring jupyter-notebook-runtime (ADR 0018):
//! `client/` (the `ChannelReferenceExecutor` — references executed as frames
//! over a client channel) and `server/` (the `ComposedPathNotebookRuntime` —
//! the ready-made registry + executor wiring). All re-exported flat.

pub mod client;
pub mod server;

pub use client::ChannelReferenceExecutor;
pub use server::ComposedPathNotebookRuntime;
