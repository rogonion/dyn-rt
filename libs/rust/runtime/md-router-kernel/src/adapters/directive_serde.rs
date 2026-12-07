//! Directive (de)serialization via serde (ADR 0002/0003): the ONLY place the
//! toml/json/yaml format crates are imported (behind the `toml` / `json` /
//! `yaml` features). The functions are generic over the directive instance —
//! today that is [`DirectiveKernelRequest`] for `dynrt.md-router-kernel.config`;
//! each kernel's own directive shape gets its own def type and reuses these.
//!
//! - serialize: instance + format + tag -> payload text -> fenced markdown
//!   (`to_fence` spaced form, `to_fence_url` url-like form)
//! - deserialize: code markdown + key -> the typed instance (`from_cell`), or
//!   raw payload + format (`from_payload`)

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::application::kernel::extract_cell;
use crate::domain::kernel::{
    CellDirectives, DIRECTIVE_INFO_PREFIX, DIRECTIVE_INFO_QUERY, KERNEL_CONFIG_KEY,
};
use crate::error::MdRouterKernelError;

/// Serializes `instance` as the declared `format` payload text (toml/json/yaml).
pub fn to_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdRouterKernelError> {
    match format {
        "toml" => toml_payload(instance, format),
        "json" => json_payload(instance, format),
        "yaml" => yaml_payload(instance, format),
        other => Err(MdRouterKernelError::DirectiveSerialize {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Renders the directive as a fenced markdown block, spaced tag form:
/// ```` ```toml dynrt.<tag>\n<payload>\n``` ````.
pub fn to_fence<T: Serialize>(
    tag: &str,
    instance: &T,
    format: &str,
) -> Result<String, MdRouterKernelError> {
    let payload = to_payload(instance, format)?;
    Ok(format!(
        "```{format} {DIRECTIVE_INFO_PREFIX}{tag}\n{}\n```\n",
        payload.trim_end()
    ))
}

/// Renders the directive as a fenced markdown block, url-like tag form:
/// ```` ```toml?dynrt=<tag>\n<payload>\n``` ````.
pub fn to_fence_url<T: Serialize>(
    tag: &str,
    instance: &T,
    format: &str,
) -> Result<String, MdRouterKernelError> {
    let payload = to_payload(instance, format)?;
    Ok(format!(
        "```{format}?{DIRECTIVE_INFO_QUERY}{tag}\n{}\n```\n",
        payload.trim_end()
    ))
}

/// Parses raw payload text as its declared `format` into the typed instance.
pub fn from_payload<T: DeserializeOwned>(
    format: &str,
    raw: &str,
) -> Result<T, MdRouterKernelError> {
    match format {
        "toml" => toml_parse(raw, format),
        "json" => json_parse(raw, format),
        "yaml" => yaml_parse(raw, format),
        other => Err(MdRouterKernelError::ConfigParse {
            format: other.to_string(),
            message: "unknown format (expected toml|json|yaml)".to_string(),
        }),
    }
}

/// Extracts the directive tagged `key` from raw cell markdown and deserializes
/// its payload into the typed instance. Returns `Ok(None)` when the cell has
/// no directive with that key.
pub fn from_cell<T: DeserializeOwned>(
    code: &str,
    key: &str,
) -> Result<Option<T>, MdRouterKernelError> {
    let cell: CellDirectives = extract_cell(&ComrakParser::new(), code)?;
    if key == KERNEL_CONFIG_KEY {
        if let Some(request) = &cell.kernel_request {
            return Ok(Some(from_payload(&request.format, &request.raw)?));
        }
        return Ok(None);
    }
    for directive in &cell.instructions {
        if directive.key == key {
            return Ok(Some(from_payload(&directive.format, &directive.value)?));
        }
    }
    Ok(None)
}

// --- per-format helpers: each is a no-op error when its feature is off -------

fn toml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdRouterKernelError> {
    #[cfg(feature = "toml")]
    {
        toml::to_string(instance).map_err(|err| MdRouterKernelError::DirectiveSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        Err(MdRouterKernelError::DirectiveSerialize {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn toml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdRouterKernelError> {
    #[cfg(feature = "toml")]
    {
        toml::from_str(raw).map_err(|err| MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "toml"))]
    {
        Err(MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: "toml feature not enabled".to_string(),
        })
    }
}

fn json_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdRouterKernelError> {
    #[cfg(feature = "json")]
    {
        serde_json::to_string_pretty(instance).map_err(|err| {
            MdRouterKernelError::DirectiveSerialize {
                format: format.to_string(),
                message: err.to_string(),
            }
        })
    }
    #[cfg(not(feature = "json"))]
    {
        Err(MdRouterKernelError::DirectiveSerialize {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn json_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdRouterKernelError> {
    #[cfg(feature = "json")]
    {
        serde_json::from_str(raw).map_err(|err| MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "json"))]
    {
        Err(MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: "json feature not enabled".to_string(),
        })
    }
}

fn yaml_payload<T: Serialize>(instance: &T, format: &str) -> Result<String, MdRouterKernelError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::to_string(instance).map_err(|err| MdRouterKernelError::DirectiveSerialize {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        Err(MdRouterKernelError::DirectiveSerialize {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}

fn yaml_parse<T: DeserializeOwned>(raw: &str, format: &str) -> Result<T, MdRouterKernelError> {
    #[cfg(feature = "yaml")]
    {
        serde_yaml::from_str(raw).map_err(|err| MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: err.to_string(),
        })
    }
    #[cfg(not(feature = "yaml"))]
    {
        Err(MdRouterKernelError::ConfigParse {
            format: format.to_string(),
            message: "yaml feature not enabled".to_string(),
        })
    }
}
