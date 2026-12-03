//! Adapters, organized BY THE PORT THEY IMPLEMENT / their role: `runtime/`
//! (`ComposedSchemaProvider` + `ComposedSchemaRuntime` — the SchemaProvider /
//! SchemaRuntime ports) and `deser.rs` (feature `deser` — the text-input
//! adapter, implements no port; the only place serde may be imported).
//! Re-exported flat.

#[cfg(feature = "deser")]
pub mod deser;
pub mod runtime;

#[cfg(feature = "deser")]
pub use deser::*;
pub use runtime::*;
