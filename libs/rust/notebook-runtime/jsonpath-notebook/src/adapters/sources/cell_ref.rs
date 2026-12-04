//! `CellRefSource`: the reference source for in-program registries. Serves
//! the `cell` scheme (the reference carries the cell inline at the `cell`
//! prop) and delegates the `fn` scheme to the notebook-runtime `FnSource`
//! (slug or inline handler). Routing hints (`sources`/`kernels` props) are
//! stamped into the resolved cell's `metadata.dynrt`.

use async_trait::async_trait;
use dyn_rt_notebook_runtime::adapters::keys::{REF_SCHEME, SCHEME_CELL, SCHEME_FN};
use dyn_rt_notebook_runtime::domain::nbformat::{CELL_METADATA, DYNRT_METADATA};
use dyn_rt_notebook_runtime::domain::{EntityMap, SourceError, SourceService, box_reflect};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::source::{FnSource, stamp_reference_hints};

/// The `id()` of the cell-ref source.
pub const CELL_REF_ID: &str = "cell-ref";

/// Reference prop holding the inline cell entity (scheme `cell`).
pub const REF_CELL_INLINE: &str = "cell";

pub struct CellRefSource {
    /// The fn source this delegates `fn`-scheme references to — it OWNS the
    /// fn registry (ADR 0011 amendment 15), so register functions on it.
    pub fn_source: FnSource,
}

impl CellRefSource {
    pub fn new() -> Self {
        CellRefSource {
            fn_source: FnSource::new(),
        }
    }

    /// With a specific fn source (e.g. one with functions registered, or a
    /// clone sharing another source's registry).
    pub fn with_fn_source(fn_source: FnSource) -> Self {
        CellRefSource { fn_source }
    }
}

impl Default for CellRefSource {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl SourceService for CellRefSource {
    fn id(&self) -> &str {
        CELL_REF_ID
    }

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => CELL_REF_ID.to_string(),
            "kind" => "source".to_string(),
            "schemes" => vec![SCHEME_CELL.to_string(), SCHEME_FN.to_string()],
        }
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let scheme = reference.get_str(REF_SCHEME).unwrap_or(SCHEME_CELL);
        match scheme {
            SCHEME_FN => self.fn_source.retrieve(reference).await,
            SCHEME_CELL => {
                let mut cell = reference
                    .get(REF_CELL_INLINE)
                    .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>())
                    .cloned()
                    .ok_or_else(|| {
                        SourceError::UnsupportedReference(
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
            other => Err(SourceError::UnsupportedReference(format!(
                "cell-ref source does not serve scheme {other:?}"
            ))),
        }
    }
}
