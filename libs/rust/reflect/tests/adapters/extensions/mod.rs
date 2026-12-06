//! Extension adapter suites, mirroring `src/adapters/extensions/` (feature-gated).

#[cfg(any(feature = "serde-json", feature = "serde-yaml", feature = "serde-toml"))]
mod deser;
#[cfg(feature = "serde-json")]
mod serde_json;
#[cfg(feature = "serde-toml")]
mod serde_toml;
#[cfg(feature = "serde-yaml")]
mod serde_yaml;
