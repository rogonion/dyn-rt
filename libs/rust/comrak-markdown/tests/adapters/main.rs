//! Adapter-layer suite for comrak-markdown (ADR 0009): one submodule per
//! `src/adapters/` file, mirroring the adapter folder.

#[path = "../common/mod.rs"]
mod common;

mod comrak;
