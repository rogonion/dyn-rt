//! dyn-rt reference-router-kernel module (ADR 0018/0019): a jupyter-server
//! `KernelBackend` (kernelspec `reference-router`) that is a ROUTER BY LOOKUP:
//! a routed code cell carries a `dynrt.reference-router-kernel.lookup` snippet
//! (`reference_db_type`, optional `op = resolve|run`) plus a provider-params
//! snippet `dynrt.reference-router-kernel.lookup.<db_type>` (handed raw to the
//! selected provider — the jsonpath one uses dyn-rt-jsonpath patterns). The
//! [`application::kernel::ReferenceRegistry`] maps db types to
//! [`domain::kernel::ReferenceProvider`]s; the provider resolves the key to a
//! [`domain::kernel::Reference`]. `op = "resolve"` returns the reference;
//! `op = "run"` re-routes the referenced code (inline, or notebook+cell_id via
//! the contents service) to its kernel through the server's `KernelRouter`,
//! passing the original execution flags through untouched.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — the lookup/reference model + `ReferenceProvider` port.
//! - `application/kernel/` — `ReferenceRegistry`, lookup parsing (router-level
//!   fields only), `ReferenceRouterKernel`. Providers are NOT here — they live
//!   in their own crates implementing `domain::kernel::ReferenceProvider`.
//! - `adapters/kernel.rs` — `ReferenceRouterProvisioner` + `register_on` for an
//!   md-router-kernel provisioner.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::ReferenceRouterError;
