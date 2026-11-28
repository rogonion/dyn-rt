//! Domain-layer suites for path (ADR 0009): one submodule per
//! `src/domain/` file, so the test tree mirrors the domain folder.

#[path = "../common/mod.rs"]
mod common;

mod lineage;
mod parse;
mod registry;
