//! md kernel application, kernel subdomain (ADR 0018): directive extraction
//! over the comrak-markdown post-processor loop, and the `MdKernel`
//! `KernelBackend` implementation that dispatches cells to handlers.

pub mod directives;
pub mod md_kernel;

pub use directives::*;
pub use md_kernel::*;
