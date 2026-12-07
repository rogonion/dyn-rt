//! The jsonpath reference provider (ADR 0018/0019): a
//! `JsonPathRegistry<Reference>` keyed by JSONPath patterns; `find` parses the
//! provider-params snippet (`key = "<jsonpath>"`) and matches the key against
//! the registered patterns via the lineage index. The pattern grammar belongs
//! to `dyn-rt-jsonpath`.

use std::sync::Mutex;

use dyn_rt_jsonpath::{
    JsonPathRegistry, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, parse_path,
};
use dyn_rt_reflect::{as_map, box_reflect};

use crate::domain::kernel::{Reference, ReferenceProvider};
use crate::error::ReferenceRouterError;

use super::invoke::parse_snippet;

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

    /// Registers `reference` under the JSONPath `pattern` (e.g.
    /// `$.cells[*]` with a `cell_id` prop distinguishing entries).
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

    fn find(
        &self,
        format: &str,
        raw_params: &str,
    ) -> Result<Option<Reference>, ReferenceRouterError> {
        // provider grammar: a table with a `key` jsonpath
        let tokenizer = RegexPathTokenizer;
        let tree = parse_snippet(format, raw_params)?;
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
