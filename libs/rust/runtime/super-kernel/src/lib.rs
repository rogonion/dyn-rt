//! dyn-rt super-kernel module (ADR 0018/0019): the dyn-rt kernel backend of
//! the jupyter-server runtime. The Jupyter protocol passes a kernel only
//! `code` + `cell_id` + flags — so for dyn-rt the **code string is the
//! metadata carrier**: code cells contain markdown, and dyn-rt directives
//! ride inside it as `<!-- dynrt:key value -->` HTML comments or
//! ` ```dynrt.key ` fenced blocks. The nbformat itself is never extended.
//!
//! The [`application::kernel::SuperKernel`] parses that markdown with
//! `dyn-rt-comrak-markdown`, extracts the directives into an `EntityMap`, and
//! dispatches on the `dynrt:kernel` directive to a registered
//! [`domain::kernel::DirectiveHandler`] (rust-fn, jsonpath-notebook, … plug in
//! here). A default handler catches cells without a `dynrt:kernel` directive.
//!
//! Layers, split by subdomain (`{domain|application|adapters}/kernel/`):
//! - `domain/kernel.rs` — the directive model + the `DirectiveHandler` port.
//! - `application/kernel/` — directive extraction (a comrak `PostProcessor`)
//!   and the `SuperKernel` `KernelBackend` implementation.
//! - `adapters/kernel.rs` — `SuperKernelProvisioner`, launching super-kernels
//!   for the `dynrt` kernel spec of a jupyter-server.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::kernel::*;
pub use domain::kernel::*;
pub use error::SuperKernelError;
