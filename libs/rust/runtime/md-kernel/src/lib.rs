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
//! ```toml dynrt.md-kernel.config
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
//! Fenced blocks tagged in their info string (```` ```toml dynrt.<key> ````,
//! or url-like ```` ```toml?dynrt=<key> ````) carry directive payloads — the
//! tag is the true determiner; `<!--dynrt-directive-->` /
//! `<!--dynrt-kernel-request-->` HTML comments are optional annotations. The
//! md kernel processes ONLY the first kernel-configuration snippet
//! (`dynrt.md-kernel.config`, first-come-first-serve) and routes on it (exact
//! `name`, else `tags`/`capabilities` in declared order, else the default
//! handler). The routed [`domain::kernel::DirectiveHandler`] receives the
//! ENTIRE markdown code as-is (the parsed AST root + the raw `code` string)
//! and interprets the instruction blocks (rust-fn, jsonpath-notebook, … plug
//! in here).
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
