//! Adapters: `channel` (`ChannelReferenceExecutor` — references executed as
//! frames over a client channel) and `composed` (`ComposedPathNotebookRuntime`
//! — the ready-made registry + executor wiring).

pub mod channel;
pub mod composed;

pub use channel::ChannelReferenceExecutor;
pub use composed::ComposedPathNotebookRuntime;
