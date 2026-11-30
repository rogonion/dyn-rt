//! Adapter-layer suites for the jupyter-notebook-runtime module (ADR
//! 0004/0009): one submodule per `src/adapters/` file, so the test tree
//! mirrors the adapter folder.

#[path = "../common/mod.rs"]
mod common;

#[cfg(feature = "fn")]
mod fn_backend;
