//! Application-layer suites for jupyter-server (ADR 0004/0009), mirroring
//! `src/application/server/`.

#[path = "../common/mod.rs"]
mod common;

mod contents;
mod dispatch;
mod kernel_manager;
mod sessions;
