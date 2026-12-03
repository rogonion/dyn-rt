//! Client-face adapters: the two doors of the [`ReferenceExecutor`] seam —
//! `channel` (REMOTE: references executed as frames over a client channel
//! through a server to a kernel) and `local` (LOCAL: references executed as
//! direct in-process fn-registry calls, no frames).

pub mod channel;
pub mod local;

pub use channel::ChannelReferenceExecutor;
pub use local::LocalReferenceExecutor;
