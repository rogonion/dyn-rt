//! Adapters, split by ROLE mirroring jupyter-notebook-runtime (ADR 0018):
//! `client/` (the executor seam: `ChannelReferenceExecutor` — references
//! executed REMOTELY as frames over a client channel; `LocalReferenceExecutor`
//! — executed LOCALLY as direct fn-registry calls) and `server/` (the
//! `ComposedPathNotebookRuntime` — the ready-made registry + executor wiring).
//! All re-exported flat.

pub mod client;
pub mod server;

pub use client::{ChannelReferenceExecutor, LocalReferenceExecutor};
pub use server::ComposedPathNotebookRuntime;
