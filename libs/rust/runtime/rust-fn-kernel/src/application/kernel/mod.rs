//! rust-fn-kernel application, kernel subdomain (ADR 0018/0019): the
//! standalone `FnRegistry`, invoke-snippet parsing + argument resolution, and
//! the `RustFnKernel` `KernelBackend` implementation.

pub mod invoke;
pub mod registry;
pub mod rust_fn_kernel;

pub use invoke::*;
pub use registry::*;
pub use rust_fn_kernel::*;
