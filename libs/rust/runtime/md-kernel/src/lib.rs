//! dyn-rt md-kernel module (ADR 0018/0019): the dyn-rt kernel backend of
//! the jupyter-server runtime — a markdown kernel that is also an internal
//! kernel registry/router. The Jupyter protocol passes a kernel only
//! `code`, `cell_id` and flags, so for dyn-rt the code string is the
//! metadata carrier: code cells contain markdown, and dyn-rt directives
//! ride inside it. The nbformat itself is never extended.
//!
//! Directive syntax in a code cell:
//!
//! ````text
//! <!--dynrt-directive-->
//! <!--dynrt-kernel-request-->
//! ```toml dynrt.md-kernel.config
//! name = "rust-fn"
//! tags = ["fn", "local"]
//! capabilities = ["stream"]
//! ```
//! <!--dynrt-kernel-request-->
//! ```toml dynrt.rust-fn-kernel.invoke
//! fn_name = "compute"
//! ```
//! <!--dynrt-directive-->
//! ````
//!
//! `<!--dynrt-directive-->` toggles the directive envelope,
//! `<!--dynrt-kernel-request-->` the kernel-request section. Fenced blocks
//! tagged in their info string (```` ```toml dynrt.<key> ````, or url-like
//! ```` ```toml?dynrt=<key> ````) carry directive payloads. The md kernel
//! parses ONLY the kernel-request configuration and routes on it (exact
//! `name`, else `tags`/`capabilities` in declared order, else the default
//! handler); the routed [`domain::kernel::DirectiveHandler`] receives the
//! parsed AST itself and interprets the instruction blocks (rust-fn,
//! jsonpath-notebook, … plug in here).
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — the directive model + the `DirectiveHandler` port.
//! - `application/kernel/` — directive extraction (a comrak `PostProcessor`)
//!   and the `MdKernel` `KernelBackend` implementation.
//! - `adapters/kernel.rs` — `MdKernelProvisioner`, launching md kernels
//!   for the `dynrt` kernel spec of a jupyter-server.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::MdKernelError;
