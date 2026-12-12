//! Typed construction + deconstruction of key-router-kernel directives
//! (ADR 0002/0003: serde + serde_json are imported ONLY here, behind the
//! `toml` / `yaml` / `json` features, on top of `dyn-rt-md-directive`'s
//! `directive_serde` adapter). Build lookup cells from a typed struct — no string
//! concatenation — and read them back typed:
//!
//! ```toml
//! type = "jsonpath"     # optional; default "hashmap"
//! key = "$.refs.add"    # any JSON-shaped scalar key
//! ```
//!
//! is `LookupPayload::jsonpath("$.refs.add")`. The inject side is typed too:
//! [`ResolvedDirective::to_directive`](crate::domain::kernel::ResolvedDirective::to_directive)
//! / `to_fence` build the fence a registry entry injects into the cell.

use serde::{Deserialize, Serialize};

use dyn_rt_md_directive::adapters::directive_serde::{DirectiveExt, fence_of};
use dyn_rt_md_directive::application::{Directives, extract};
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_uri::application::parse as parse_uri;
use dyn_rt_uri::domain::{Uri, UriReference};

use crate::domain::kernel::{HASHMAP_PROCESSOR, KERNEL_AUTHORITY, LOOKUP_URI, LookupKey};
use crate::domain::lookup::{LookupRequest, is_lookup};
use crate::error::KeyRouterError;

/// An arbitrary payload value (native scalars) — the JSON shape, uniform
/// across the toml/json/yaml body formats.
pub type PayloadValue = serde_json::Value;

/// The typed body of a `dynrt://key-router-kernel/lookup` directive.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct LookupPayload {
    /// The lookup processor `type` (wire field name `type`; skip = default
    /// `"hashmap"`).
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub processor_type: Option<String>,
    /// The lookup `key` — any JSON-shaped scalar (string / number / bool).
    pub key: PayloadValue,
}

/// The lookup op's parsed URI (`dynrt://key-router-kernel/lookup`).
pub fn lookup_uri() -> Uri {
    match parse_uri(LOOKUP_URI) {
        Ok(UriReference::Absolute(uri)) => uri,
        _ => panic!("LOOKUP_URI must be an absolute URI"),
    }
}

impl LookupPayload {
    /// A lookup with the default (`hashmap`) processor and the given key.
    pub fn hashmap<V: Serialize>(key: &V) -> Result<Self, KeyRouterError> {
        Self::new(None, key)
    }

    /// A lookup under the `jsonpath` processor with a JSONPath string key.
    pub fn jsonpath(path: &str) -> Self {
        LookupPayload {
            processor_type: Some(crate::domain::kernel::JSONPATH_PROCESSOR.to_string()),
            key: PayloadValue::String(path.to_string()),
        }
    }

    /// A lookup under an explicit processor `type` with a serializable key.
    pub fn new<V: Serialize>(
        processor_type: Option<&str>,
        key: &V,
    ) -> Result<Self, KeyRouterError> {
        Ok(LookupPayload {
            processor_type: processor_type.map(str::to_string),
            key: serde_json::to_value(key).map_err(|err| KeyRouterError::Payload {
                message: err.to_string(),
            })?,
        })
    }

    /// The processor `type` this payload selects (default `"hashmap"`).
    pub fn processor(&self) -> &str {
        self.processor_type.as_deref().unwrap_or(HASHMAP_PROCESSOR)
    }

    /// Builds the lookup directive (body serialized as `format`).
    pub fn to_directive(&self, format: &str) -> Result<Directive, KeyRouterError> {
        Directive::from_typed(lookup_uri(), format, self).map_err(|err| KeyRouterError::Payload {
            message: err.to_string(),
        })
    }

    /// Renders just the lookup fence (spaced form) as `format`.
    pub fn to_fence(&self, format: &str) -> Result<String, KeyRouterError> {
        fence_of(&lookup_uri(), self, format).map_err(|err| KeyRouterError::Payload {
            message: err.to_string(),
        })
    }

    /// Deconstructs a lookup directive back into the typed payload. Errors when
    /// the directive is not `dynrt://key-router-kernel/lookup`.
    pub fn from_directive(directive: &Directive) -> Result<Self, KeyRouterError> {
        if !is_lookup(directive) {
            return Err(KeyRouterError::Payload {
                message: format!(
                    "not a lookup directive: {} (authority {KERNEL_AUTHORITY})",
                    directive.uri.to_uri_string()
                ),
            });
        }
        directive
            .cast::<LookupPayload>()
            .map_err(|err| KeyRouterError::Payload {
                message: err.to_string(),
            })
    }

    /// Reads the first lookup directive out of a code cell's markdown.
    /// `Ok(None)` when the cell has no lookup directive.
    pub fn from_cell(code: &str) -> Result<Option<Self>, KeyRouterError> {
        let set = extract(code).map_err(|err| KeyRouterError::Payload {
            message: err.to_string(),
        })?;
        Ok(match set.get(LOOKUP_URI) {
            Some(directive) => Some(Self::from_directive(directive)?),
            None => None,
        })
    }

    /// Bridges the typed payload to the domain execution input: the key as a
    /// [`LookupKey`] (JSON round-trip into a reflect value, then
    /// `LookupKey::from_reflect` normalization) + the processor type.
    pub fn to_lookup_request(&self) -> Result<LookupRequest, KeyRouterError> {
        let json = serde_json::to_string(&self.key).map_err(|err| KeyRouterError::Payload {
            message: err.to_string(),
        })?;
        let value =
            dyn_rt_reflect::adapters::extensions::deser::from_json_str(&json).map_err(|err| {
                KeyRouterError::Payload {
                    message: err.to_string(),
                }
            })?;
        Ok(LookupRequest {
            processor_type: self.processor().to_string(),
            key: LookupKey::from_reflect(value)?,
        })
    }
}

/// Extracts the lookup directive of a parsed cell as a typed payload, if any.
pub fn lookup_of(set: &Directives) -> Result<Option<LookupPayload>, KeyRouterError> {
    for directive in set.as_slice() {
        let is_ours = directive
            .uri
            .authority
            .as_ref()
            .is_some_and(|a| a.host.to_uri_string() == KERNEL_AUTHORITY);
        if is_ours {
            return LookupPayload::from_directive(directive).map(Some);
        }
    }
    Ok(None)
}
