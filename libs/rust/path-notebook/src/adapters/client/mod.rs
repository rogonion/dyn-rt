//! Client-face adapters: how references are executed as frames from the
//! consumer side (`ChannelReferenceExecutor` over a client channel).

pub mod channel;

pub use channel::ChannelReferenceExecutor;
