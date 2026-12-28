//! dyn-rt key-router-kernel module (ADR 0018/0019/0023): a **middleware
//! kernel** (see the classification grammar in `dyn-rt-md-uri-router-kernel`)
//! behind the `dynrt` router. It resolves a
//! `dynrt://key-router-kernel/lookup` directive's `key` — ANY hashable reflect
//! value, not just strings — against a shared [`LookupRegistry`] port, injects
//! the resolved directive into the cell as a new un-stamped fence, and sends the
//! whole cell back to the `dynrt` router for the next hop (the stamp chain is
//! the loop guard). It never executes cells itself.
//!
//! The registry is processor-based (ADR 0023): a central hashmap of
//! `LookupKey -> ResolvedDirective` plus registered [`LookupProcessor`]s.
//! The lookup directive's optional `type` field picks the processor
//! (`"hashmap"` default = exact full-comparison lookup; `"jsonpath"` =
//! canonicalized path patterns with lineage/score matching). Processors get
//! `canonicalize` (pre-registration) and `on_registered`/`on_removed` hooks so
//! they can build and maintain their own indexes — one registry can hold
//! jsonpath, typeid, or any other key kind side by side.
//!
//! Layers, split by subdomain (`{domain|adapters}/kernel/` — no application
//! layer; the resolve flow is the composite `KeyRouterKernel` port's default
//! method, ADR 0024):
//! - `domain/kernel.rs` — op URI consts, `ReflectKey`/`LookupKey`,
//!   `ResolvedDirective`, and the composite `KeyRouterKernel` port
//!   (`resolve_cell` default flow); `domain/processor.rs` — the
//!   `LookupRegistry` + `LookupProcessor` ports + `RegisterMode`;
//!   `domain/lookup.rs` — the lookup directive grammar + AST injection.
//! - `adapters/registry.rs` — `KeyRegistry` core + `DefaultLookupRegistry`
//!   (the port impl); `adapters/processors.rs` — built-in hashmap/jsonpath
//!   processors; `adapters/kernel/` — `DefaultKeyRouterKernel`
//!   (`default.rs`), `KeyRouterProvisioner` + `register_on` + `wire_router`
//!   (`mod.rs`, kernelspec `key-router`); `adapters/directives.rs` — typed
//!   lookup-directive builders.
//!
//! Replaces the old-generation reference-router design and the earlier
//! jsonpath-only router: the key is the address, whatever its kind.

// Reflect values are not Send/Sync, so the shared registry Arc is not either —
// fine for the single-threaded in-process server (same as jupyter-server).
#![allow(clippy::arc_with_non_send_sync)]

pub mod adapters;
pub mod domain;
pub mod error;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub use adapters::directives::*;
pub use adapters::kernel::*;
pub use adapters::processors::*;
pub use adapters::registry::*;
pub use domain::*;
pub use error::KeyRouterError;
