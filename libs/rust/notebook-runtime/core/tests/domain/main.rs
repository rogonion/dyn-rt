//! Domain suite for the notebook-runtime module (ADR 0004/0009):
//! tests/domain/ mirrors src/domain/ — `error.rs` (the shared adapter-level
//! error vocabulary) and `ports.rs` (the per-port files under src/domain/ports/).

pub mod error;
pub mod ports;
