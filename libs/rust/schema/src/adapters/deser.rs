//! Deserialization adapters (feature `deser`): parse JSON / YAML / TOML text
//! into a reflect-able value tree. This is the only file in the crate that
//! imports the serde format crates (ADR 0002).
//!
//! This is step 1 of 2-step deserialization (see go's `Deserializer`):
//! text -> a reflect-able general value; step 2 is `application::conversion`
//! into the schema-dictated shape. Cross-format parsing into
//! `serde_json::Value` works because it implements `Deserialize` for any
//! self-describing format; XML is intentionally not covered (no serde value
//! enum for it).
//!
//! YAML and TOML take a `native` flag: `native == false` normalizes the
//! document into `serde_json::Value` so all formats share one tree shape;
//! `native == true` keeps the format's own tree (`serde_yaml::Value` /
//! `toml::Value`, via dyn-rt-reflect's `serde-yaml` / `serde-toml` adapters),
//! preserving format-specific scalars (a TOML datetime stays a real
//! datetime instead of toml's opaque `$toml_private_datetime` marker map in
//! the normalized tree). JSON's native tree already is `serde_json::Value`,
//! so `from_json_str` takes no flag.

use dyn_rt_reflect::Reflect;

use crate::domain::SchemaError;

fn map_err(text: &str) -> impl FnOnce(serde_json::Error) -> SchemaError + '_ {
    move |err| SchemaError::DeserializationFailed {
        message: format!("json: {err} in {text:?}"),
    }
}

/// Parses JSON text into a reflect-able value (`serde_json::Value`).
pub fn from_json_str(text: &str) -> Result<Box<dyn Reflect>, SchemaError> {
    serde_json::from_str::<serde_json::Value>(text)
        .map(|value| Box::new(value) as Box<dyn Reflect>)
        .map_err(map_err(text))
}

/// Parses YAML text into a reflect-able value.
///
/// `native == false` parses as `serde_json::Value` (uniform cross-format
/// tree); `native == true` keeps `serde_yaml::Value` (reflect feature
/// `serde-yaml`).
pub fn from_yaml_str(text: &str, native: bool) -> Result<Box<dyn Reflect>, SchemaError> {
    if native {
        serde_yaml::from_str::<serde_yaml::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| SchemaError::DeserializationFailed {
                message: format!("yaml (native): {err} in {text:?}"),
            })
    } else {
        serde_yaml::from_str::<serde_json::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| SchemaError::DeserializationFailed {
                message: format!("yaml: {err} in {text:?}"),
            })
    }
}

/// Parses TOML text into a reflect-able value.
///
/// `native == false` parses as `serde_json::Value` (uniform cross-format
/// tree; note TOML datetimes then arrive as toml's opaque
/// `$toml_private_datetime` marker map); `native == true` keeps
/// `toml::Value` (reflect feature `serde-toml`, datetimes stay datetimes).
pub fn from_toml_str(text: &str, native: bool) -> Result<Box<dyn Reflect>, SchemaError> {
    if native {
        toml::from_str::<toml::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| SchemaError::DeserializationFailed {
                message: format!("toml (native): {err} in {text:?}"),
            })
    } else {
        toml::from_str::<serde_json::Value>(text)
            .map(|value| Box::new(value) as Box<dyn Reflect>)
            .map_err(|err| SchemaError::DeserializationFailed {
                message: format!("toml: {err} in {text:?}"),
            })
    }
}
