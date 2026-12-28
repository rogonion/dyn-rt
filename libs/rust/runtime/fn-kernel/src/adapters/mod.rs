//! fn-kernel adapters (ADR 0018/0019/0024): the DEFAULT implementations of the
//! domain ports — `registry.rs` (`DefaultFnRegistry`) and `kernel/`
//! (`DefaultFnKernel`, `FnKernelProvisioner`, `register_on`) — plus
//! `directives.rs`, the typed directive builders (serde + serde_json imported
//! ONLY there, behind the `toml` / `yaml` / `json` features — ADR 0002/0003).

pub mod kernel;
pub mod registry;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub mod directives;

pub use kernel::*;
pub use registry::*;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub use directives::*;
