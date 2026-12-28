//! Adapter-layer suites for md-directive (ADR 0004/0009), mirroring
//! `src/adapters/`.

// render_directive is used by the application suite only
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;

mod directive_serde;
