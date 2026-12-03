//! Domain-layer suite for schema (ADR 0004/0009): tests mirror the
//! `src/domain/` ROLE folders — `reference` (entry contract + SchemaError),
//! `server` (SchemaProvider port), `client` (SchemaRuntime use cases),
//! `kernel` (the per-entry execution runners).

#[path = "../common/mod.rs"]
mod common;

pub mod client;
pub mod kernel;
pub mod reference;
pub mod server;
