//! fn-kernel adapters (ADR 0018/0019/0024): the DEFAULT implementations of the
//! domain ports — `registry.rs` (`DefaultFnRegistry`) and `kernel/`
//! (`DefaultFnKernel`, `FnKernelProvisioner`, `register_on`).

pub mod kernel;
pub mod registry;

pub use kernel::*;
pub use registry::*;
