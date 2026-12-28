//! Adapter-layer suites for jupyter-client (ADR 0004/0009), mirroring
//! `src/adapters/client/`.

#[path = "../common/mod.rs"]
mod common;

mod default_client;
mod inprocess;
