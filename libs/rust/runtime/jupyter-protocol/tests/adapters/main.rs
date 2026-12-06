//! Adapter-layer suite for jupyter-protocol (ADR 0009): one submodule per
//! `src/adapters/` file, mirroring the adapter folder.

#[path = "../common/mod.rs"]
mod common;

mod serde_json;
