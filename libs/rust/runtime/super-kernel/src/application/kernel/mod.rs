//! super-kernel application, kernel subdomain (ADR 0018): directive extraction
//! over the comrak-markdown post-processor loop, and the `SuperKernel`
//! `KernelBackend` implementation that dispatches cells to handlers.

pub mod directives;
pub mod super_kernel;

pub use directives::*;
pub use super_kernel::*;
