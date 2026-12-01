//! `FnLocator` (ADR 0011): the `Locator` of the in-program fn runtime.
//! Standalone (usable in a polyglot runtime) — references are
//! `{scheme:"fn", fn: "slug" | <InlineHandler>, args: {…}}`
//! ([`REF_FN`]/[`REF_ARGS`]) and resolve to callable cells
//! (`metadata.dynrt = {contract: "fn", fn | handler, args}`). Routing hints
//! (`locators`/`kernels` props) are copied into the cell's `metadata.dynrt`
//! so they track all the way to `execute`.

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::adapters::kernel::keys::{REF_KERNELS, REF_LOCATORS};
use crate::adapters::kernel::runtimes::InlineHandler;
use crate::domain::wire::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN,
    DYNRT_HANDLER, DYNRT_KERNELS, DYNRT_LOCATORS, DYNRT_METADATA,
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

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "locator".to_string(),
            "schemes" => vec!["fn".to_string()],
        }
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let fn_prop = reference.get(REF_FN).ok_or_else(|| {
            LocatorError::UnsupportedReference("reference missing 'fn'".to_string())
        })?;
        let args = reference
            .get(REF_ARGS)
            .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
            .cloned()
            .unwrap_or_default();
        let mut dynrt = EntityMap::new();
        dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
        // the fn prop is either a registry slug (wire-safe) or the handler
        // itself (in-program only)
        let slug = if let Some(slug) = reference.get_str(REF_FN) {
            dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
            slug.to_string()
        } else if let Some(handler) = fn_prop.reflect_as_any().downcast_ref::<InlineHandler>() {
            dynrt.insert(DYNRT_HANDLER, box_reflect(handler.reflect_clone()));
            "inline".to_string()
        } else {
            return Err(LocatorError::UnsupportedReference(
                "'fn' must be a slug string or an inline handler".to_string(),
            ));
        };
        dynrt.insert(DYNRT_ARGS, box_reflect(args));
        // routing hints track into the cell
        stamp_reference_hints(&mut dynrt, reference);
        let mut metadata = EntityMap::new();
        metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
        Ok(entity_map! {
            CELL_TYPE => "code".to_string(),
            CELL_ID => slug,
            CELL_SOURCE => "".to_string(),
            CELL_METADATA => metadata,
        })
    }
}

/// Copy the reference's routing hints (`locators`/`kernels` props) into the
/// cell's `metadata.dynrt`, so they travel with the cell to `execute`.
pub fn stamp_reference_hints(dynrt: &mut EntityMap, reference: &EntityMap) {
    for (ref_key, dynrt_key) in [(REF_LOCATORS, DYNRT_LOCATORS), (REF_KERNELS, DYNRT_KERNELS)] {
        if let Some(hints) = reference.get(ref_key) {
            dynrt.insert(dynrt_key, hints.reflect_clone());
        }
    }
}
