//! Data-driven suite for the runner ADAPTERS layer (ADR 0004/0009):
//! tests/adapters/ mirrors src/adapters/ — one dir/file per adapter.

mod contexts;
mod locators;
#[cfg(feature = "file-store")]
mod nbformat;
