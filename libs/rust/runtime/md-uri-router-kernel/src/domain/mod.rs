//! md-uri-router-kernel domain, split by subdomain (ADR 0018/0019):
//! `kernel.rs` (stamp constants + the `UriKernelRegistry` / `KernelRouter` role
//! ports + the composite `UriRouterKernel` port) and `directives.rs` (the
//! directive extraction + in-band stamp helpers).

pub mod directives;
pub mod kernel;

pub use directives::*;
pub use kernel::*;
