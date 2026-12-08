//! dyn-rt md-router-kernel module (ADR 0018/0019): the dyn-rt **proxy kernel** of the
//! jupyter-server runtime — a markdown kernel that routes each code cell to an
//! ordinary server kernel. The Jupyter protocol passes a kernel only `code`,
//! `cell_id` and flags, so for dyn-rt the code string is the metadata carrier:
//! code cells contain markdown, and the FIRST fenced block tagged in its info
//! string is the kernel request:
//!
//! ````text
//! ```toml dynrt.md-router-kernel.config
//! name = "rust-fn"
//! tags = ["fn", "local"]
//! capabilities = ["stream"]
//! ```
//!
//! ```toml dynrt.rust-fn-kernel.invoke
//! fn_name = "compute"
//! ```
//! ````
//!
//! The config snippet is a SUPERSET of the kernelspec shape (`name`,
//! `display_name`, `language`, plus `tags` / `capabilities` matched against
//! spec metadata). The md router kernel parses ONLY that first snippet
//! (first-come-first-serve), resolves it against the kernelspecs the server
//! offers (exact name, then tags, then capabilities), and forwards the
//! ORIGINAL request message to that kernel through the [`domain::kernel::KernelRouter`]
//! port — implemented by `ServerKernelRouter` over the server's
//! `DefaultKernelManager::dispatch_by_name`. Downstream kernels (rust-fn,
//! jsonpath-notebook, …) are therefore ordinary `KernelBackend`s the server
//! can also bind to a session directly; the md router kernel never interprets the
//! cell's instruction blocks — the downstream kernel parses the markdown
//! itself. Two loop guards: routing to the md router kernel's own spec (`dynrt`) is
//! refused, and every forwarded message is STAMPED in the envelope metadata
//! (`dynrt.proxied_by` = proxy instance id, `dynrt.proxy_chain` = the chain so
//! far) — any md-router-kernel instance receiving an already-stamped message refuses
//! to proxy again, so loops cannot form even across distributed instances.
//! `<!--dynrt-directive-->` HTML comments are optional annotations.
//!
//! The generic directive machinery (tag grammar, comrak extraction into a
//! `DirectiveManager`, serde payload adapter) lives in `dyn-rt-md-directive-old`;
//! this crate adds only its own kernel-config key/request shape on top.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — the `KERNEL_CONFIG_KEY`, the `DirectiveKernelRequest`
//!   data shape, and the `KernelRouter` port.
//! - `application/kernel/` — folding `dyn-rt-md-directive-old`' extracted directives
//!   into `CellDirectives` and the `MdRouterKernel` `KernelBackend` proxy
//!   implementation.
//! - `adapters/kernel.rs` — `ServerKernelRouter`, `MdRouterKernelProvisioner`, and
//!   `compose_in_process_server` wiring for a jupyter-server.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::MdRouterKernelError;
