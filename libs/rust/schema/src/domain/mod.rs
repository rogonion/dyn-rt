//! Domain layer, split by ROLE mirroring jupyter-notebook-runtime and
//! path-notebook (ADR 0018 amendment 5): `reference` (the shared entry
//! contract: `entry_args`/`result_value`, the options + outcome types, and
//! the `SchemaError` enum), `server` (the `SchemaProvider` port — the hub
//! holding the validator/converter registries), `client` (the `SchemaRuntime`
//! port — the consumer-facing execution use cases), `kernel` (how ONE entry
//! executes and its result is interpreted). Re-exported flat.

pub mod client;
pub mod kernel;
pub mod reference;
pub mod server;

pub use client::*;
pub use kernel::*;
pub use reference::*;
pub use server::*;
