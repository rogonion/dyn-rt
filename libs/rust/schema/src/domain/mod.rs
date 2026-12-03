//! Domain layer, organized BY PORT (ADR 0014): `reference.rs` — the shared
//! entry contract (`entry_args` / `result_value`, the options + outcome
//! types); `provider.rs` — the `SchemaProvider` port; `runtime.rs` — the
//! `SchemaRuntime` port (execution use cases as default methods); `error.rs` —
//! the module's `SchemaError`. Re-exported flat.

pub mod error;
pub mod provider;
pub mod reference;
pub mod runtime;

pub use error::SchemaError;
pub use provider::*;
pub use reference::*;
pub use runtime::*;
