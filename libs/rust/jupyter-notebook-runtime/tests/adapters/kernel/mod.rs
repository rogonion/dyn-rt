//! Adapter suites for src/adapters/kernel/ (the absorbed execution-core
//! adapters + the fn backend), mirroring the source folder.

pub mod contexts;
#[cfg(feature = "fn")]
#[path = "fn_backend.rs"]
mod fn_backend;
pub mod keys;
pub mod kind;
pub mod runtimes;
