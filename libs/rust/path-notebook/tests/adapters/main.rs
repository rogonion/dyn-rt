//! Adapter-layer suites for path-notebook (ADR 0009), organized by the port
//! each adapter file implements: `locators/`, `registry/`, and `polyglot.rs`
//! (the cross-port router).

pub mod locators;
pub mod polyglot;
pub mod registry;
