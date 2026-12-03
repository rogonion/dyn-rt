//! Data-driven suite for the notebook-runtime ADAPTERS layer (ADR 0004/0009):
//! tests/adapters/ mirrors src/adapters/ — one dir/file per adapter.

mod contexts;
mod keys;
mod kind;
mod locators;
#[cfg(feature = "file-store")]
mod nbformat;
mod runtimes;
mod sinks;
