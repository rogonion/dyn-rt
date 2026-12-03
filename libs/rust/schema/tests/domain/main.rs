//! Domain-layer suite for schema (ADR 0004/0009): tests/domain/ mirrors
//! src/domain/, organized by port — `reference.rs` (the entry contract),
//! `provider.rs` (the SchemaProvider port), `runtime.rs` (the SchemaRuntime
//! port use cases).

#[path = "../common/mod.rs"]
mod common;

pub mod provider;
pub mod reference;
pub mod runtime;
