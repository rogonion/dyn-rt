//! Adapter-layer test suites for schema (ADR 0009): one file per
//! src/adapters/ file.

#[path = "../common/mod.rs"]
mod common;

mod composed;

#[cfg(feature = "deser")]
mod deser;
