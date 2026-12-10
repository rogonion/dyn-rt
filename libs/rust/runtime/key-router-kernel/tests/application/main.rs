// Reflect values are not Send/Sync — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

//! Test suites for the application layer (ADR 0009): tests/application/ mirrors src/application/.

#[path = "../common/mod.rs"]
mod common;

mod key_router_kernel;
mod lookup;
mod processors;
mod registry;
