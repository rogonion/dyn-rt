//! dyn-rt jsonpath-router-kernel module (ADR 0018/0019): a **middleware
//! kernel** (see the classification grammar in `dyn-rt-md-uri-router-kernel`)
//! behind the `dynrt` router. It resolves a
//! `dynrt://jsonpath-router-kernel/lookup` directive's JSONPath `key` against
//! a shared `JsonPathRegistry<ResolvedDirective>`, injects the resolved
//! directive into the cell as a new un-stamped fence, and sends the whole cell
//! back to the `dynrt` router for the next hop (the stamp chain is the loop
//! guard). It never executes cells itself.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — op URI consts, `ResolvedDirective`.
//! - `application/kernel/` — `LookupRegistry` (shared registry wrapper),
//!   lookup parsing/resolution + AST injection, `JsonPathRouterKernel`.
//! - `adapters/kernel.rs` — `JsonPathRouterProvisioner` (kernelspec
//!   `jsonpath-router`) + `register_on` + `wire_router`.
//!
//! Supersedes the old-generation `dyn-rt-jsonpath-reference-provider` /
//! `dyn-rt-reference-router-kernel` pair (no ReferenceProvider port, no db_type
//! dispatch — the jsonpath IS the address).

// Reflect values are not Send/Sync, so the shared registry Arc is not either —
// fine for the single-threaded in-process server (same as jupyter-server).
#![allow(clippy::arc_with_non_send_sync)]

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::JsonPathRouterError;
