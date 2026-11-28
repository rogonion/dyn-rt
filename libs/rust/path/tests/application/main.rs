//! Application-layer suites for path (ADR 0009): one submodule per
//! `src/application/` file, so the test tree mirrors the application folder.

#[path = "../common/mod.rs"]
mod common;

mod lineage;
mod parse;
mod registry;
