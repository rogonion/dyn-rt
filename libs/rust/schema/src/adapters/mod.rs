//! Adapters: the composed schema runtime (provider + registries wired over
//! path-notebook) and, behind the `deser` feature, text deserialization.

pub mod composed;
#[cfg(feature = "deser")]
pub mod deser;

pub use composed::*;
