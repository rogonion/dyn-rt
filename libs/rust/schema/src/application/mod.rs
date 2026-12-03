//! Application use cases for schema, grouped by ROLE (ADR 0018 amendment 5):
//! `client/` — the tree walks (`walk`: the static recursive walk over
//! collection kinds that drives the registry execution at each concrete
//! path, consumer side) and `kernel/` — the LOCAL fallback execution over
//! pure `TypeInfo` (`convert` / `validate`, used when no registry entry
//! matches, and callable from custom handlers). Re-exported flat.

pub mod client;
pub mod kernel;

pub use client::*;
pub use kernel::*;
