//! Notebook-runtime domain (ADR 0011): the nbformat key contract, the shared
//! adapter-level errors, and the PORTS — one file per port role under
//! `ports/` (`source`, `context`, `dispatcher`, `executor`, `runtime`), each
//! owning its error enum. Std-only plus `dyn-rt-reflect` and `async-trait`
//! (both std-only underneath — ADR 0002 amended); entity values are
//! `Box<dyn Reflect>`.
//!
//! The core has no concept of execution kind, run info, hooks, streams or
//! budgets — those live in adapters (the kind vocabulary in `adapters::kind`,
//! run info in `adapters::run`).

pub mod error;
pub mod nbformat;
pub mod ports;

// EntityMap/box_reflect/entity_map! live in dyn-rt-reflect (they implement the
// Reflect port, so they are reflect adapters); re-exported here for compatibility
pub use dyn_rt_reflect::{EntityMap, box_reflect};
pub use error::{
    CapabilityNotFound, ERR_CAPABILITY_NOT_FOUND, ERR_NOT_IMPLEMENTED, ERR_UNSUPPORTED_SIGNATURE,
    NotImplemented, UnsupportedSignature,
};
pub use nbformat::{content_id_of, kernel_id_of, set_dynrt};
pub use ports::*;
