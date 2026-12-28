//! Domain-layer suites for jupyter-protocol (ADR 0004/0009), mirroring
//! `src/domain/`: `nbformat/` and `server/`.

#[path = "../common/mod.rs"]
mod common;

mod nbformat;
mod server;
