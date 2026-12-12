// Reflect values are not Send/Sync — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

//! Test suites for the adapters layer (ADR 0009): tests/adapters/ mirrors src/adapters/.

#[path = "../common/mod.rs"]
mod common;

mod default;
mod directives;
mod fixtures;
mod kernel;
mod processors;
mod registry;
