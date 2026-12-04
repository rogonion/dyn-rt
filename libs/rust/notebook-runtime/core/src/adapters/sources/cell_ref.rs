//! `CellRefSource` (ADR 0011 amendment 19): the generic INLINE-CELL source.
//! Serves ONLY the `cell` scheme — the reference carries the cell entity
//! inline at the `cell` prop (`{scheme:"cell", cell:{…}}`). Any other scheme
//! is `UnsupportedReference`; routing to e.g. the `fn` scheme belongs to the
//! runtime's source registry (the rust-fn crate's `FnSource` serves `fn`),
//! NOT to this source. Routing hints (`sources`/`contents`/`kernels`/…) are
//! stamped into the resolved cell's `metadata.dynrt`.

use async_trait::async_trait;

use crate::adapters::hints::stamp_reference_hints;
use crate::adapters::keys::{REF_SCHEME, SCHEME_CELL};
use crate::domain::nbformat::{CELL_METADATA, DYNRT_METADATA};
use crate::domain::{EntityMap, SourceError, SourceService, box_reflect};
use crate::entity_map;

/// The `id()` of the cell-ref source.
pub const CELL_REF_ID: &str = "cell-ref";

/// Reference prop holding the inline cell entity (scheme `cell`).
pub const REF_CELL_INLINE: &str = "cell";

/// The inline-cell source: `{scheme:"cell", cell:{…}}` → the cell itself.
#[derive(Default)]
pub struct CellRefSource;

impl CellRefSource {
    pub fn new() -> Self {
        CellRefSource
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
            "schemes" => vec![SCHEME_CELL.to_string()],
        }
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let scheme = reference.get_str(REF_SCHEME).unwrap_or(SCHEME_CELL);
        if scheme != SCHEME_CELL {
            return Err(SourceError::UnsupportedReference(format!(
                "cell-ref source does not serve scheme {scheme:?}"
            )));
        }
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
}
