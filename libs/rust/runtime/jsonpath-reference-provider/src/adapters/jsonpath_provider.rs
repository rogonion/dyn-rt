//! The jsonpath reference provider (ADR 0018/0019): a
//! `JsonPathRegistry<Reference>` keyed by JSONPath patterns. The router hands
//! `find` the ENTIRE RAW cell markdown; this provider recognizes its OWN
//! directive tag in it and parses its own grammar:
//!
//! ```toml
//! # dynrt.jsonpath-reference-provider.lookup — the provider's own tag
//! key = "$.refs.add"
//! ```
//!
//! The `key` is matched against the registered patterns via the lineage index
//! (the pattern grammar belongs to `dyn-rt-jsonpath`). The router never sees
//! any of this.

use std::sync::Mutex;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jsonpath::{
    JsonPathRegistry, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, parse_path,
};
use dyn_rt_md_router_kernel::application::kernel::extract_cell;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_reference_router_kernel::error::ReferenceRouterError;
use dyn_rt_reflect::{Reflect, as_map, box_reflect};

/// The provider's own directive tag (without the `dynrt.` prefix):
/// `dynrt.jsonpath-reference-provider.lookup`.
pub const LOOKUP_KEY: &str = "jsonpath-reference-provider.lookup";

/// The jsonpath provider: db_type `jsonpath`.
pub struct JsonPathReferenceIndex {
    registry: Mutex<JsonPathRegistry<Reference>>,
}

impl Default for JsonPathReferenceIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonPathReferenceIndex {
    pub fn new() -> Self {
        JsonPathReferenceIndex {
            registry: Mutex::new(JsonPathRegistry::new()),
        }
    }

    /// Registers `reference` under the JSONPath `pattern` (e.g. `$.refs.add`).
    pub fn register(
        &self,
        pattern: &str,
        reference: Reference,
    ) -> Result<(), ReferenceRouterError> {
        let tokenizer = RegexPathTokenizer;
        let pattern = PathPattern::new(parse_path(&tokenizer, pattern)).map_err(|err| {
            ReferenceRouterError::LookupParse {
                message: format!("invalid registered pattern {pattern:?}: {err}"),
            }
        })?;
        self.registry
            .lock()
            .expect("registry lock")
            .set(
                &pattern.canonical.clone(),
                pattern,
                reference,
                SetMode::FailIfExists,
            )
            .map_err(|err| ReferenceRouterError::LookupParse {
                message: err.to_string(),
            })?;
        Ok(())
    }

    /// The registered pattern names (canonical), sorted.
    pub fn keys(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .registry
            .lock()
            .expect("registry lock")
            .names()
            .iter()
            .map(|name| name.to_string())
            .collect();
        names.sort();
        names
    }
}

impl ReferenceProvider for JsonPathReferenceIndex {
    fn db_type(&self) -> &str {
        "jsonpath"
    }

    fn find(&self, code: &str) -> Result<Option<Reference>, ReferenceRouterError> {
        // the provider recognizes its OWN tag in the raw cell markdown
        let parser = ComrakParser::new();
        let cell = extract_cell(&parser, code).map_err(|err| ReferenceRouterError::Markdown {
            message: err.to_string(),
        })?;
        let directive = cell
            .instructions
            .iter()
            .find(|d| d.key == LOOKUP_KEY)
            .ok_or_else(|| ReferenceRouterError::LookupParse {
                message: format!("no dynrt.{LOOKUP_KEY} snippet in cell"),
            })?;
        // provider grammar (ours, not the router's): a table with a `key` jsonpath
        let tokenizer = RegexPathTokenizer;
        let tree = parse_snippet(&directive.format, &directive.value)?;
        let map = as_map(&*tree).ok_or_else(|| ReferenceRouterError::LookupParse {
            message: "jsonpath lookup params are not a table".to_string(),
        })?;
        let key = map
            .reflect_get(&box_reflect("key".to_string()))
            .and_then(|v| v.reflect_scalar_string())
            .ok_or_else(|| ReferenceRouterError::LookupParse {
                message: "jsonpath lookup params lack a string key".to_string(),
            })?;
        let parsed = parse_path(&tokenizer, &key);
        let registry = self.registry.lock().expect("registry lock");
        let hits = registry.lineage().matching(&parsed);
        for hit in hits {
            if let Some(entry) = registry.get(&hit.name) {
                return Ok(Some(entry.value.clone()));
            }
        }
        Ok(None)
    }
}

/// Parses the provider's own snippet payload as its declared format into a
/// reflect tree via reflect's deser helpers (features `toml` / `yaml` / `json`
/// of this crate map to reflect's `serde-toml` / `serde-yaml` / `serde-json`).
fn parse_snippet(format: &str, payload: &str) -> Result<Box<dyn Reflect>, ReferenceRouterError> {
    #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
    {
        dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, payload, false)
            .map_err(|err| ReferenceRouterError::LookupParse {
                message: err.to_string(),
            })
    }
    #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
    {
        Err(ReferenceRouterError::LookupParse {
            message: "no snippet format feature enabled (toml/yaml/json)".to_string(),
        })
    }
}
