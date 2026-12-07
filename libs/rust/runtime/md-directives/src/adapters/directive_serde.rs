//! Directive (de)serialization via serde (ADR 0002/0003): the ONLY place the
//! toml/json/yaml format crates are imported (behind the `toml` / `json` /
//! `yaml` features). Generic over the directive's target shape — each kernel
//! defines its own (e.g. md-router-kernel's `DirectiveKernelRequest`).
//!
//! - `DirectiveExt::as::<T>()` — payload -> typed struct (the "cast"; lives here as
//!   an extension trait because the format crates may only be imported in adapters)
//! - `Directive::from_typed(key, format, &instance)` — typed struct -> Directive
//! - `DirectiveCell` — compose directives into a whole code-cell markdown
//! - `fence_of` / `fence_url_of` — single typed directive -> fence markdown

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::application::DirectiveManager;
use crate::domain::{Directive, DirectiveKey};
use crate::error::MdDirectivesError;

/// Extension trait giving `Directive` its serde-powered methods.
pub trait DirectiveExt {
    /// Deserializes the payload into `T` as the directive's code-block type/format. (`as` is a keyword, so the method is `cast`.)
    fn cast<T: DeserializeOwned>(&self) -> Result<T, MdDirectivesError>;

    /// Serializes `instance` as `format` and wraps it in a Directive with `key`.
    fn from_typed<T: Serialize>(
        key: DirectiveKey,
        format: &str,
        instance: &T,
    ) -> Result<Directive, MdDirectivesError>;
}

impl DirectiveExt for Directive {
    fn cast<T: DeserializeOwned>(&self) -> Result<T, MdDirectivesError> {
        from_payload(&self.format, &self.value)
    }

    fn from_typed<T: Serialize>(
        key: DirectiveKey,
        format: &str,
        instance: &T,
    ) -> Result<Directive, MdDirectivesError> {
        let value = to_payload(instance, format)?;
        Ok(Directive {
            key,
            format: format.to_string(),
            value,
        })
    }
}

/// First directive with exact `domain`, deserialized into `T`.
pub fn extract_first<T: DeserializeOwned>(
    manager: &DirectiveManager,
    domain: &str,
) -> Result<Option<T>, MdDirectivesError> {
    match manager.get(domain) {
        Some(directive) => Ok(Some(directive.cast::<T>()?)),
        None => Ok(None),
    }
}

/// Serializes `instance` as the declared `format` payload text.
pub fn to_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectivesError> {
    match format {
        "toml" => toml_payload(instance, format),
        "json" => json_payload(instance, format),
        "yaml" => yaml_payload(instance, format),
        other => Err(MdDirectivesError::PayloadSerialize {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Parses raw payload text as its declared `format` into the typed shape.
pub fn from_payload<T: DeserializeOwned>(format: &str, raw: &str) -> Result<T, MdDirectivesError> {
    match format {
        "toml" => toml_parse(raw, format),
        "json" => json_parse(raw, format),
        "yaml" => yaml_parse(raw, format),
        other => Err(MdDirectivesError::PayloadParse {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Renders a typed directive as a fenced markdown block, spaced tag form.
pub fn fence_of<T: Serialize>(
    key: &DirectiveKey,
    instance: &T,
    format: &str,
) -> Result<String, MdDirectivesError> {
    Ok(Directive::from_typed(key.clone(), format, instance)?.to_fence())
}

/// Renders a typed directive as a fenced markdown block, url-like tag form.
pub fn fence_url_of<T: Serialize>(
    key: &DirectiveKey,
    instance: &T,
    format: &str,
) -> Result<String, MdDirectivesError> {
    Ok(Directive::from_typed(key.clone(), format, instance)?.to_fence_url())
}

/// Composes directives into a whole code-cell markdown (the construction side;
/// `DirectiveManager::from_code(cell.to_markdown())` is the inverse).
#[derive(Debug, Default)]
pub struct DirectiveCell {
    directives: Vec<Directive>,
}

impl DirectiveCell {
    pub fn new() -> Self {
        DirectiveCell::default()
    }

    /// Builds a cell from already-extracted directives (e.g. re-render a
    /// parsed cell's directives back to markdown).
    pub fn from_directives(directives: Vec<Directive>) -> Self {
        DirectiveCell { directives }
    }

    /// Serializes `instance` as `format` and appends the directive.
    pub fn add<T: Serialize>(
        mut self,
        key: DirectiveKey,
        format: &str,
        instance: &T,
    ) -> Result<Self, MdDirectivesError> {
        self.directives
            .push(Directive::from_typed(key, format, instance)?);
        Ok(self)
    }

    /// Appends an already-textual payload (no serde).
    pub fn add_raw(mut self, key: DirectiveKey, format: &str, payload: &str) -> Self {
        self.directives.push(Directive {
            key,
            format: format.to_string(),
            value: payload.trim_end().to_string(),
        });
        self
    }

    /// Renders the whole code-cell markdown (fences joined by blank lines).
    pub fn to_markdown(&self) -> String {
        self.directives
            .iter()
            .map(|directive| directive.to_fence())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn len(&self) -> usize {
        self.directives.len()
    }

    pub fn is_empty(&self) -> bool {
        self.directives.is_empty()
    }
}

// --- per-format helpers: each is a no-op error when its feature is off -------

fn toml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectivesError> {
    #[cfg(feature = "toml")]
    {
        toml::to_string(instance).map_err(|err| MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        let _ = instance;
        Err(MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn toml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectivesError> {
    #[cfg(feature = "toml")]
    {
        toml::from_str(raw).map_err(|err| MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        let _ = raw;
        Err(MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn json_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectivesError> {
    #[cfg(feature = "json")]
    {
        serde_json::to_string_pretty(instance).map_err(|err| MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "json"))]
    {
        let _ = instance;
        Err(MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn json_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectivesError> {
    #[cfg(feature = "json")]
    {
        serde_json::from_str(raw).map_err(|err| MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "json"))]
    {
        let _ = raw;
        Err(MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn yaml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectivesError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::to_string(instance).map_err(|err| MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = instance;
        Err(MdDirectivesError::PayloadSerialize {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}

fn yaml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectivesError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::from_str(raw).map_err(|err| MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = raw;
        Err(MdDirectivesError::PayloadParse {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}
