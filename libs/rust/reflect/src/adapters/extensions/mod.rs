//! Extension adapters: external crates' value types behind opt-in features
//! (ADR 0002/0003 — external crates are imported only here, only when the
//! consumer enables the feature). These are the JSON/YAML/TOML wire
//! representations; `dyn-rt-reflect` itself stays dependency-light.

#[cfg(feature = "serde-json")]
pub mod serde_json;
#[cfg(feature = "serde-toml")]
pub mod serde_toml;
#[cfg(feature = "serde-yaml")]
pub mod serde_yaml;

// text -> reflect-able value tree helpers (moved from the schema module);
// each function is gated on its own format feature inside the module
#[cfg(any(feature = "serde-json", feature = "serde-yaml", feature = "serde-toml"))]
pub mod deser;
#[cfg(any(feature = "serde-json", feature = "serde-yaml", feature = "serde-toml"))]
pub use deser::*;
