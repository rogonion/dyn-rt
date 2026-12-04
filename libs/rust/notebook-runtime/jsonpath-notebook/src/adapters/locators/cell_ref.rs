//! `CellRefLocator`: the reference locator for in-program registries. Serves
//! the `cell` scheme (the reference carries the cell inline at the `cell`
//! prop) and delegates the `fn` scheme to the notebook-runtime `FnLocator`
//! (slug or inline handler). Routing hints (`locators`/`kernels` props) are
//! stamped into the resolved cell's `metadata.dynrt`.

use async_trait::async_trait;
use dyn_rt_notebook_runtime::adapters::keys::{REF_SCHEME, SCHEME_CELL, SCHEME_FN};
use dyn_rt_notebook_runtime::domain::nbformat::{CELL_METADATA, DYNRT_METADATA};
use dyn_rt_notebook_runtime::domain::{EntityMap, Locator, LocatorError, box_reflect};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::locator::{FnLocator, stamp_reference_hints};

/// The `id()` of the cell-ref locator.
pub const CELL_REF_ID: &str = "cell-ref";

/// Reference prop holding the inline cell entity (scheme `cell`).
pub const REF_CELL_INLINE: &str = "cell";

pub struct CellRefLocator {
    /// The fn locator this delegates `fn`-scheme references to — it OWNS the
    /// fn registry (ADR 0011 amendment 15), so register functions on it.
    pub fn_locator: FnLocator,
}

impl CellRefLocator {
    pub fn new() -> Self {
        CellRefLocator {
            fn_locator: FnLocator::new(),
        }
    }

    /// With a specific fn locator (e.g. one with functions registered, or a
    /// clone sharing another locator's registry).
    pub fn with_fn_locator(fn_locator: FnLocator) -> Self {
        CellRefLocator { fn_locator }
    }
}

impl Default for CellRefLocator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl Locator for CellRefLocator {
    fn id(&self) -> &str {
        CELL_REF_ID
    }

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => CELL_REF_ID.to_string(),
            "kind" => "locator".to_string(),
            "schemes" => vec![SCHEME_CELL.to_string(), SCHEME_FN.to_string()],
        }
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let scheme = reference.get_str(REF_SCHEME).unwrap_or(SCHEME_CELL);
        match scheme {
            SCHEME_FN => self.fn_locator.locate(reference).await,
            SCHEME_CELL => {
                let mut cell = reference
                    .get(REF_CELL_INLINE)
                    .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
                    .cloned()
                    .ok_or_else(|| {
                        LocatorError::UnsupportedReference(
                            "cell reference missing 'cell' entity".to_string(),
                        )
                    })?;
                // stamp the routing hints into the cell's metadata.dynrt
                if !cell.contains_key(CELL_METADATA) {
                    cell.insert(CELL_METADATA, box_reflect(EntityMap::new()));
                }
                let metadata = cell
                    .get_mut(CELL_METADATA)
                    .and_then(|v| v.reflect_as_any_mut().downcast_mut::<EntityMap>())
                    .expect("metadata slot was just created as an EntityMap");
                if !metadata.contains_key(DYNRT_METADATA) {
                    metadata.insert(DYNRT_METADATA, box_reflect(EntityMap::new()));
                }
                let dynrt = metadata
                    .get_mut(DYNRT_METADATA)
                    .and_then(|v| v.reflect_as_any_mut().downcast_mut::<EntityMap>())
                    .expect("dynrt slot was just created as an EntityMap");
                stamp_reference_hints(dynrt, reference);
                Ok(cell)
            }
            other => Err(LocatorError::UnsupportedReference(format!(
                "cell-ref locator does not serve scheme {other:?}"
            ))),
        }
    }
}
