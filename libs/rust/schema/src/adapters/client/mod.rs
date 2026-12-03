//! Consumer-side adapters: text deserialization (feature `deser`).

#[cfg(feature = "deser")]
pub mod deser;

#[cfg(feature = "deser")]
pub use deser::*;
