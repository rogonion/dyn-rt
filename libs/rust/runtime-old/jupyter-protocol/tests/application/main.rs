//! Application-layer suites for jupyter-protocol (ADR 0004/0009), mirroring
//! `src/application/`: `nbformat/` and `server/`.

#[path = "../common/mod.rs"]
mod common;

mod nbformat;
mod server;
