//! md router kernel application, kernel subdomain (ADR 0018): directive extraction
//! over the comrak-markdown post-processor loop, and the `MdRouterKernel`
//! `KernelBackend` implementation that dispatches cells to handlers.

pub mod directives;
pub mod md_router_kernel;

pub use directives::*;
pub use md_router_kernel::*;
