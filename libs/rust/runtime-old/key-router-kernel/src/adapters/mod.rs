//! key-router-kernel adapters (ADR 0018/0019/0023/0024): the DEFAULT
//! implementations of the domain ports — `registry.rs` (`KeyRegistry` core +
//! `DefaultLookupRegistry` handle), `processors.rs` (the built-in
//! `HashmapLookupProcessor` / `JsonpathLookupProcessor`), `kernel/`
//! (`DefaultKeyRouterKernel`, `KeyRouterProvisioner`, `register_on`,
//! `wire_router`), and `directives.rs` (typed directive builders; serde +
//! serde_json imported ONLY there behind the `toml`/`yaml`/`json` features —
//! ADR 0002/0003).

pub mod kernel;
pub mod processors;
pub mod registry;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub mod directives;

pub use kernel::*;
pub use processors::*;
pub use registry::*;

#[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
pub use directives::*;
