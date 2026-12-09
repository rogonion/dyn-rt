//! dyn-rt rust-fn-kernel module (ADR 0018/0019, URI-directive rewrite): a
//! jupyter-server **leaf kernel** executing registered Rust functions named by
//! a `dynrt://rust-fn-kernel/invoke` directive in a routed code cell, with a
//! shared read-write session [`FnContext`] manipulated via
//! `dynrt://rust-fn-kernel/ctx/*` directives. Routed by
//! `dyn-rt-md-uri-router-kernel` (or session-bound directly); never routes.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — op URI constants, arg-type consts, `InvokeSpec`.
//! - `application/kernel/` — `FnRegistry` + `FnContext` (shared state),
//!   invoke/ctx directive parsing + argument resolution, `RustFnKernel`.
//! - `adapters/kernel.rs` — `RustFnProvisioner` (kernelspec `rust-fn`) +
//!   `register_on` to plug the spec into a `dyn-rt-md-uri-router-kernel`
//!   provisioner (its `uri_patterns` metadata seeds the router registry).
//!
//! The quarantined dot-tag predecessor lives in `dyn-rt-rust-fn-kernel-old`.

// Reflect values are not Send/Sync, so the shared registry/ctx Arcs are not either —
// fine for the single-threaded in-process server (same as jupyter-server).
#![allow(clippy::arc_with_non_send_sync)]

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::RustFnError;
