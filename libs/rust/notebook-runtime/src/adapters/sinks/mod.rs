//! `EventSink`-port adapters (ADR 0011 amendment 10): in-program sinks for
//! the streaming output events — `collect.rs` (record every event) and
//! `broadcast.rs` (subscribe listeners, the channel-style fan-out a wrapper
//! server would use).

pub mod broadcast;
pub mod collect;

pub use broadcast::BroadcastSink;
pub use collect::CollectSink;
