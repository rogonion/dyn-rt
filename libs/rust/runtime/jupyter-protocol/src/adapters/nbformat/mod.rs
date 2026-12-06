//! nbformat adapters (ADR 0002/0003): external crates imported only here,
//! behind features.

#[cfg(feature = "serde-json")]
pub mod serde_json;
