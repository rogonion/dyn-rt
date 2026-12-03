//! Application-layer test suites for schema (ADR 0009): one folder per
//! src/application/ role — `client/` (the tree walks) and `kernel/` (the
//! local TypeInfo fallback converter/validator).

#[path = "../common/mod.rs"]
mod common;

pub mod client;
pub mod kernel;
