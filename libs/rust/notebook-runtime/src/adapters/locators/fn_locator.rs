//! `FnLocator` (ADR 0011): the `Locator` of the in-program fn runtime.
//! Standalone (usable in a polyglot runtime) — references are
//! `{fn: "slug", args: {…}}` ([`REF_FN`]/[`REF_ARGS`]) and resolve to callable
//! cells (`metadata.dynrt = {contract: "fn", fn, args}`).

use async_trait::async_trait;

use crate::domain::nbformat::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN,
    DYNRT_METADATA,
};
use crate::domain::{EntityMap, Locator, LocatorError, box_reflect};
use crate::entity_map;

/// Reference key: the fn slug to call.
pub const REF_FN: &str = "fn";
/// Reference key: the args entity for the call.
pub const REF_ARGS: &str = "args";

/// The `id()` of the fn locator (and fn kernel).
pub const FN_ID: &str = "fn";

pub struct FnLocator;

impl FnLocator {
    pub fn new() -> Self {
        FnLocator
    }

    /// The locator's descriptor entity (standard `DESC_*` keys).
    pub fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "locator".to_string(),
            "schemes" => vec!["fn".to_string()],
        }
    }
}

impl Default for FnLocator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl Locator for FnLocator {
    fn id(&self) -> &str {
        FN_ID
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let slug = reference.get_str(REF_FN).ok_or_else(|| {
            LocatorError::UnsupportedReference("reference missing 'fn'".to_string())
        })?;
        let args = reference
            .get(REF_ARGS)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
            .cloned()
            .unwrap_or_default();
        let mut dynrt = EntityMap::new();
        dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
        dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
        dynrt.insert(DYNRT_ARGS, box_reflect(args));
        let mut metadata = EntityMap::new();
        metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
        Ok(entity_map! {
            CELL_TYPE => "code".to_string(),
            CELL_ID => slug.to_string(),
            CELL_SOURCE => "".to_string(),
            CELL_METADATA => metadata,
        })
    }
}
