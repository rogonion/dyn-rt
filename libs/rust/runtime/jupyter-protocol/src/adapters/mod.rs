//! Adapters for the jupyter-protocol module. External crates are imported
//! ONLY here, behind features (ADR 0002/0003).

#[cfg(feature = "serde-json")]
pub mod serde_json;
