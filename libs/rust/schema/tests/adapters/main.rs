//! Adapter-layer test suites for schema (ADR 0009): one folder per
//! src/adapters/ role — `server/` (the composed provider/runtime) and
//! `client/` (the deser text-format adapters, feature `deser`).

#[path = "../common/mod.rs"]
mod common;

pub mod client;
pub mod server;
