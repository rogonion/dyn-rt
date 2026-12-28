// Reflect values are not Send/Sync — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

//! Test suites for the domain layer (ADR 0009): tests/domain/ mirrors src/domain/.

#[path = "../common/mod.rs"]
mod common;

mod ctx;
mod invoke;
mod kernel;
