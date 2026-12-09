//! dyn-rt rust-fn-kernel module (ADR 0018/0019): a jupyter-server
//! `KernelBackend` (kernelspec `rust-fn`) that executes **registered rust
//! functions** named by `dynrt.rust-fn-kernel.invoke` snippets in routed code
//! cells. Reachable two ways, both via the plain server ports: a session binds
//! `rust-fn` directly, or the md-router-kernel routes a cell whose first
//! `dynrt.md-router-kernel.config` names it.
//!
//! The wire format is text by necessity, so the invoke snippet carries a
//! function NAME plus argument tables — functions are registered beforehand
//! in a standalone [`application::kernel::FnRegistry`] (Arc-shared across
//! kernel instances; `register` / `remove` / `merge` / `get` / `names`). Once
//! parsed, arguments and results are native reflect values: `type = "value"`
//! args are literals from the snippet, `type = "invocation"` args call
//! another registered fn to produce the native value in-program.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — the invoke model.
//! - `application/kernel/` — `FnRegistry`, invoke parsing + argument
//!   resolution, and the `RustFnKernel` backend (`registry()` getter for
//!   external management, `invoke()` for direct in-process calls returning
//!   the raw reflect value).
//! - `adapters/kernel.rs` — `RustFnProvisioner` (spec `rust-fn`) + a helper to
//!   register it on an md-router-kernel provisioner.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::RustFnError;
