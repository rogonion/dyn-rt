//! rust-fn-kernel application, kernel subdomain.

pub mod invoke;
pub mod registry;
pub mod rust_fn_kernel;

pub use invoke::*;
pub use registry::*;
pub use rust_fn_kernel::*;
