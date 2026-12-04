//! `FnLocator` (ADR 0011, amendment 15): the `Locator` of the in-program fn
//! runtime — and the OWNER of the fn registry ([`FnRegistry`], shared via
//! `Rc`; `FnLocator: Clone` clones share the same registry). References are
//! `{scheme:"fn", fn: "slug" | <InlineHandler>, args: {…}}`
//! ([`REF_FN`]/[`REF_ARGS`]); `locate` resolves a slug through the registry
//! (unknown slug → `NotFound`, missing required arg → `FnError::MissingArg`)
//! and embeds the function POINTER into the resolved cell
//! (`metadata.dynrt.handler`), so the kernel only executes what the cell
//! carries. The cell keeps `metadata.dynrt = {contract: "fn", fn: slug,
//! handler, args}`; routing hints (`locators`/`kernels` props) are copied into
//! the cell's `metadata.dynrt` so they track all the way to `execute`.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::registry::FnRegistry;
use dyn_rt_notebook_runtime::adapters::keys::{REF_ARGS, REF_FN, REF_KERNELS, REF_LOCATORS};
use dyn_rt_notebook_runtime::adapters::runtimes::{Handler, InlineHandler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN,
    DYNRT_HANDLER, DYNRT_KERNELS, DYNRT_LOCATORS, DYNRT_METADATA, DYNRT_REQUIRED_ARGS,
};
use dyn_rt_notebook_runtime::domain::{EntityMap, Locator, LocatorError, box_reflect};
use dyn_rt_notebook_runtime::entity_map;

/// The `id()` of the fn locator (and fn kernel).
pub const FN_ID: &str = "fn";

/// The fn locator: resolves fn references AND manages the fn registry.
pub struct FnLocator {
    registry: Rc<FnRegistry>,
}

impl FnLocator {
    pub fn new() -> Self {
        FnLocator {
            registry: Rc::new(FnRegistry::new()),
        }
    }

    /// Builder: register a function under `slug` (shared registry — clones of
    /// this locator see it too).
    pub fn register(self, slug: &str, required_args: &[&str], handler: Box<dyn Handler>) -> Self {
        self.registry.register(slug, required_args, handler);
        self
    }

    /// The shared fn registry.
    pub fn registry(&self) -> &Rc<FnRegistry> {
        &self.registry
    }
}

impl Clone for FnLocator {
    /// Clone SHARES the registry (`Rc`), it does not copy it.
    fn clone(&self) -> Self {
        FnLocator {
            registry: self.registry.clone(),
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

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "locator".to_string(),
            "schemes" => vec!["fn".to_string()],
            "tags" => vec!["registry".to_string()],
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
        // the fn prop is either a registry slug (wire-safe — resolved HERE, so
        // the cell carries the pointer) or the handler itself (in-program only)
        let slug = if let Some(slug) = reference.get_str(REF_FN) {
            let (required_args, handler) = self.registry.get(slug).ok_or_else(|| {
                LocatorError::NotFound(format!("no fn registered for slug {slug:?}"))
            })?;
            // resolve the slug to its POINTER now; the required-args check rides
            // along in the cell and is enforced at execute time (after
            // run_with_args merged the args)
            dynrt.insert(DYNRT_FN, box_reflect(slug.to_string()));
            dynrt.insert(DYNRT_HANDLER, box_reflect(InlineHandler(handler)));
            dynrt.insert(
                DYNRT_REQUIRED_ARGS,
                box_reflect(
                    required_args
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>(),
                ),
            );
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
