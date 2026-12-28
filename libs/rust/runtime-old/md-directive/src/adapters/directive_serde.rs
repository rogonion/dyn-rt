//! Body (de)serialization via serde (ADR 0002/0003): the ONLY place the
//! toml/json/yaml format crates are imported (behind the `toml` / `json` /
//! `yaml` features). Generic over the directive's target shape — each consumer
//! defines its own (e.g. md-router-kernel's DirectiveKernelRequest).
//!
//! - `DirectiveExt::cast::<T>()` — body -> typed struct (the "cast"; `as` is a
//!   keyword). Errors `NoBody` on pure-URI directives.
//! - `Directive::from_typed(uri, format, &instance)` — typed struct -> directive
//!   with a body; `Directive::pure(uri, format)` — pure-URI directive.
//! - `DirectiveCell` — compose directives into a whole code-cell markdown.
//! - `fence_of` / `fence_url_of` — single typed directive -> fence markdown.

use serde::Serialize;
use serde::de::DeserializeOwned;

use dyn_rt_uri::domain::Uri;

use crate::application::Directives;
use crate::domain::Directive;
use crate::error::MdDirectiveError;

/// Extension trait giving `Directive` its serde-powered methods.
pub trait DirectiveExt {
    /// Deserializes the body into `T` as the directive's format. Errors
    /// `NoBody` when the directive is pure-URI.
    fn cast<T: DeserializeOwned>(&self) -> Result<T, MdDirectiveError>;
}

impl DirectiveExt for Directive {
    fn cast<T: DeserializeOwned>(&self) -> Result<T, MdDirectiveError> {
        let body = self.body.as_ref().ok_or_else(|| MdDirectiveError::NoBody {
            uri: self.uri.to_uri_string(),
        })?;
        from_payload(&self.format, body)
    }
}

impl Directive {
    /// Serializes `instance` as `format` and wraps it in a directive with `uri`
    /// and a body.
    pub fn from_typed<T: Serialize>(
        uri: Uri,
        format: &str,
        instance: &T,
    ) -> Result<Directive, MdDirectiveError> {
        Ok(Directive {
            uri,
            format: format.to_string(),
            body: Some(to_payload(instance, format)?),
        })
    }

    /// A pure-URI directive: no body.
    pub fn pure(uri: Uri, format: &str) -> Directive {
        Directive {
            uri,
            format: format.to_string(),
            body: None,
        }
    }
}

/// First directive targeting `uri`, its body deserialized into `T`.
/// `Ok(None)` when no directive targets `uri`.
pub fn extract_first<T: DeserializeOwned>(
    set: &Directives,
    uri: &str,
) -> Result<Option<T>, MdDirectiveError> {
    match set.get(uri) {
        Some(directive) => Ok(Some(directive.cast::<T>()?)),
        None => Ok(None),
    }
}

/// Serializes `instance` as the declared `format` body text.
pub fn to_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectiveError> {
    match format {
        "toml" => toml_payload(instance, format),
        "json" => json_payload(instance, format),
        "yaml" => yaml_payload(instance, format),
        other => Err(MdDirectiveError::PayloadSerialize {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Parses raw body text as its declared `format` into the typed shape.
pub fn from_payload<T: DeserializeOwned>(format: &str, raw: &str) -> Result<T, MdDirectiveError> {
    match format {
        "toml" => toml_parse(raw, format),
        "json" => json_parse(raw, format),
        "yaml" => yaml_parse(raw, format),
        other => Err(MdDirectiveError::PayloadParse {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Renders a typed directive as a fenced block, spaced form.
pub fn fence_of<T: Serialize>(
    uri: &Uri,
    instance: &T,
    format: &str,
) -> Result<String, MdDirectiveError> {
    Ok(Directive::from_typed(uri.clone(), format, instance)?.to_fence())
}

/// Renders a typed directive as a fenced block, url-like form.
pub fn fence_url_of<T: Serialize>(
    uri: &Uri,
    instance: &T,
    format: &str,
) -> Result<String, MdDirectiveError> {
    Ok(Directive::from_typed(uri.clone(), format, instance)?.to_fence_url())
}

/// Composes directives into a whole code-cell markdown (the construction side;
/// `Directives::from_code(cell.to_markdown())` is the inverse).
#[derive(Debug, Default)]
pub struct DirectiveCell {
    directives: Vec<Directive>,
}

impl DirectiveCell {
    pub fn new() -> Self {
        DirectiveCell::default()
    }

    pub fn from_directives(directives: Vec<Directive>) -> Self {
        DirectiveCell { directives }
    }

    /// Serializes `instance` as `format` and appends the directive (with body).
    pub fn add<T: Serialize>(
        mut self,
        uri: Uri,
        format: &str,
        instance: &T,
    ) -> Result<Self, MdDirectiveError> {
        self.directives
            .push(Directive::from_typed(uri, format, instance)?);
        Ok(self)
    }

    /// Appends a directive with a raw body text (no serde); an empty `body`
    /// produces a pure-URI directive.
    pub fn add_raw(mut self, uri: Uri, format: &str, body: &str) -> Self {
        let body = body.trim();
        self.directives.push(Directive {
            uri,
            format: format.to_string(),
            body: if body.is_empty() {
                None
            } else {
                Some(body.to_string())
            },
        });
        self
    }

    /// Appends a pure-URI directive (no body).
    pub fn add_pure(mut self, uri: Uri, format: &str) -> Self {
        self.directives.push(Directive::pure(uri, format));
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

fn toml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectiveError> {
    #[cfg(feature = "toml")]
    {
        toml::to_string(instance).map_err(|err| MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        let _ = instance;
        Err(MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn toml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectiveError> {
    #[cfg(feature = "toml")]
    {
        toml::from_str(raw).map_err(|err| MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        let _ = raw;
        Err(MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn json_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectiveError> {
    #[cfg(feature = "json")]
    {
        serde_json::to_string_pretty(instance).map_err(|err| MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "json"))]
    {
        let _ = instance;
        Err(MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn json_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectiveError> {
    #[cfg(feature = "json")]
    {
        serde_json::from_str(raw).map_err(|err| MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "json"))]
    {
        let _ = raw;
        Err(MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn yaml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdDirectiveError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::to_string(instance).map_err(|err| MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = instance;
        Err(MdDirectiveError::PayloadSerialize {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}

fn yaml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdDirectiveError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::from_str(raw).map_err(|err| MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        let _ = raw;
        Err(MdDirectiveError::PayloadParse {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}
