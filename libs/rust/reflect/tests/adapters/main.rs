//! Adapter-layer suites for the reflect module (ADR 0004/0009): the test tree
//! mirrors `src/adapters/` — `built_in/` per shape category with one file per
//! type, `extensions/` for the feature-gated serde format adapters, plus the
//! cross-cutting `recursion` clone suite.

#[path = "../common/mod.rs"]
mod common;

mod built_in;
mod extensions;
mod recursion;
