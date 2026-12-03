//! Adapter-layer test suites for schema (ADR 0009), organized by the port
//! each adapter implements: `runtime/` (the composed provider/runtime) and
//! `deser.rs` (feature `deser`, the text-input adapter).

#[path = "../common/mod.rs"]
mod common;

#[cfg(feature = "deser")]
mod deser;
pub mod runtime;
