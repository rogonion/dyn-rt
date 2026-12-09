//! md-uri-router-kernel application, kernel subdomain (ADR 0018): the
//! uri-matcher-backed registry, directive/stamp helpers (extraction, stamping,
//! AST insertion, stripping), and the `MdUriRouterKernel` `KernelBackend`
//! proxy.

pub mod directives;
pub mod md_uri_router_kernel;
pub mod pattern_uri_kernel_registry;

pub use directives::*;
pub use md_uri_router_kernel::*;
pub use pattern_uri_kernel_registry::*;
