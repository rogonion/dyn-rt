//! dyn-rt fn-kernel module (ADR 0018/0019/0024, URI-directive rewrite): a
//! jupyter-server **leaf kernel** executing registered functions named by a
//! `dynrt://fn-kernel/invoke` directive in a routed code cell, with a shared
//! read-write session [`FnContext`] manipulated via `dynrt://fn-kernel/ctx/*`
//! directives. Routed by `dyn-rt-md-uri-router-kernel` (or session-bound
//! directly); never routes.
//!
//! The crate is language-neutral at the directive level — the op URIs, the
//! payload grammar and the `.ipynb` testdata are shared with other languages'
//! fn-kernel ports (e.g. TypeScript). What is Rust-specific is the DEFAULT
//! registry of Rust closures, which is an adapter, not the domain.
//!
//! Layers, split by subdomain (`{domain|adapters}/kernel/` — no application
//! layer; the execute flow is the composite `FnKernel` port's default method,
//! ADR 0024):
//! - `domain/kernel.rs` — op URI constants, `InvokeSpec`, the `FnRegistry`
//!   role port, and the composite `FnKernel` port (`execute_cell` default
//!   flow); `domain/ctx.rs` — `FnContext`; `domain/invoke.rs` — the
//!   `dynrt://fn-kernel/*` directive grammar + iopub message builders.
//! - `adapters/registry.rs` — `DefaultFnRegistry` (in-memory Rust closures);
//!   `adapters/kernel/` — `DefaultFnKernel` (`default.rs`),
//!   `FnKernelProvisioner` + `register_on` (`mod.rs`, kernelspec `fn`).

// Reflect values are not Send/Sync, so the shared registry/ctx Arcs are not either —
// fine for the single-threaded in-process server (same as jupyter-server).
#![allow(clippy::arc_with_non_send_sync)]

pub mod adapters;
pub mod domain;
pub mod error;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub use adapters::directives::*;
pub use adapters::kernel::*;
pub use adapters::registry::*;
pub use domain::*;
pub use error::FnKernelError;
