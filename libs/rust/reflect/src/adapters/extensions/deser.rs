//! Deserialization helpers (moved here from the schema module's
//! `adapters/deser.rs`): parse JSON / YAML / TOML text into a reflect-able
//! value tree. This is the only module besides the per-format adapters that
//! imports the serde format crates (ADR 0002), each function gated on its
//! feature.
//!
//! This is step 1 of 2-step deserialization (text -> a reflect-able general
//! value tree; step 2 is conversion into a target shape by the consumer).
//! Cross-format parsing into `serde_json::Value` works because it implements
//! `Deserialize` for any self-describing format; XML is intentionally not
//! covered (no serde value enum for it).
//!
//! YAML and TOML take a `native` flag: `native == false` normalizes the
//! document into `serde_json::Value` so all formats share one tree shape;
//! `native == true` keeps the format's own tree (`serde_yaml::Value` /
//! `toml::Value`, via the `serde-yaml` / `serde-toml` adapters), preserving
//! format-specific scalars (a TOML datetime stays a real datetime instead of
//! toml's opaque `$toml_private_datetime` marker map in the normalized
//! tree). JSON's native tree already is `serde_json::Value`, so
//! [`from_json_str`] takes no flag.

use crate::domain::Reflect;
use crate::error::ReflectError;

/// Parses JSON text into a reflect-able value (`serde_json::Value`).
#[cfg(feature = "serde-json")]
pub fn from_json_str(text: &str) -> Result<Box<dyn Reflect>, ReflectError> {
    serde_json::from_str::<serde_json::Value>(text)
        .map(|value| Box::new(value) as Box<dyn Reflect>)
        .map_err(|err| ReflectError::DeserializationFailed {
            message: format!("json: {err} in {text:?}"),
        })
}

/// Parses YAML text into a reflect-able value.
///
/// `native == false` parses as `serde_json::Value` (uniform cross-format
/// tree); `native == true` keeps `serde_yaml::Value` (feature `serde-yaml`).
#[cfg(feature = "serde-yaml")]
pub fn from_yaml_str(text: &str, native: bool) -> Result<Box<dyn Reflect>, ReflectError> {
    if native {
        serde_yaml::from_str::<serde_yaml::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| ReflectError::DeserializationFailed {
                message: format!("yaml (native): {err} in {text:?}"),
            })
    } else {
        serde_yaml::from_str::<serde_json::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| ReflectError::DeserializationFailed {
                message: format!("yaml: {err} in {text:?}"),
            })
    }
}

/// Parses TOML text into a reflect-able value.
///
/// `native == false` parses as `serde_json::Value` (uniform cross-format
/// tree; note TOML datetimes then arrive as toml's opaque
/// `$toml_private_datetime` marker map); `native == true` keeps
/// `toml::Value` (feature `serde-toml`, datetimes stay datetimes).
#[cfg(feature = "serde-toml")]
pub fn from_toml_str(text: &str, native: bool) -> Result<Box<dyn Reflect>, ReflectError> {
    if native {
        toml::from_str::<toml::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| ReflectError::DeserializationFailed {
                message: format!("toml (native): {err} in {text:?}"),
            })
    } else {
        toml::from_str::<serde_json::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| ReflectError::DeserializationFailed {
                message: format!("toml: {err} in {text:?}"),
            })
    }
}

/// Parses `text` as the named format (`json` / `yaml` / `toml`) into a
/// reflect-able value tree. `native` applies to yaml/toml (see above).
/// A format whose feature is not enabled is an
/// [`ReflectError::UnsupportedOperation`].
#[cfg(any(feature = "serde-json", feature = "serde-yaml", feature = "serde-toml"))]
pub fn from_str_by_format(
    format: &str,
    text: &str,
    #[cfg(any(feature = "serde-yaml", feature = "serde-toml"))] native: bool,
) -> Result<Box<dyn Reflect>, ReflectError> {
    #[cfg(not(any(feature = "serde-yaml", feature = "serde-toml")))]
    let _ = native;
    match format {
        #[cfg(feature = "serde-json")]
        "json" => from_json_str(text),
        #[cfg(feature = "serde-yaml")]
        "yaml" => from_yaml_str(text, native),
        #[cfg(feature = "serde-toml")]
        "toml" => from_toml_str(text, native),
        other => Err(ReflectError::UnsupportedOperation {
            operation: "deserialize format",
            type_name: other.to_string(),
        }),
    }
}
