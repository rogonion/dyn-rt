//! Data-driven suite for the runner ADAPTERS layer (ADR 0004/0009):
//! tests/adapters/ mirrors src/adapters/ — one file per adapter.

#[cfg(feature = "file-store")]
mod file_store;
