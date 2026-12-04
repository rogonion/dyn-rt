//! Adapter-layer suites for the reflect module (ADR 0004/0007): one submodule
//! per `src/adapters/` file, so the test tree mirrors the adapter folder.

#[path = "../common/mod.rs"]
mod common;

mod entity;
mod enum_shape;
mod indirection;
mod map;
mod recursion;
mod scalar;
mod sequence;
#[cfg(feature = "serde-json")]
mod serde_json;
#[cfg(feature = "serde-toml")]
mod serde_toml;
#[cfg(feature = "serde-yaml")]
mod serde_yaml;
mod tuple;
mod unknown;
