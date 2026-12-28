//! Adapter-layer suites for jupyter-server (ADR 0004/0009), mirroring
//! `src/adapters/server/`.

#[path = "../common/mod.rs"]
mod common;

mod contents;
mod default_server;
mod dispatch;
mod kernel_manager;
mod sessions;
