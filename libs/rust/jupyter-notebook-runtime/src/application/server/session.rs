//! Session-boot metadata propagation (ADR 0017): when a session is created for
//! a notebook path, fetch the document via [`ContentsService`], extract its
//! `metadata` (the `dynrt` extension namespace included), and hand it to kernel
//! launch — the spec's "Metadata Propagation Flow".

use dyn_rt_reflect::{EntityMap, Reflect, ReflectRef};

use crate::domain::models::ContentType;
use crate::domain::server::error::{ContentsError, SessionError};
use crate::domain::server::ports::ContentsService;
use crate::domain::wire::{DYNRT_EXPOSE, DYNRT_METADATA, NB_METADATA};

/// Fetch the notebook document at `path` and return its top-level `metadata`
/// entity (empty when absent). Used by a [`SessionManager`](crate::domain::ports::SessionManager)
/// impl before calling `KernelManager::start_kernel`.
pub async fn notebook_metadata(
    contents: &dyn ContentsService,
    path: &str,
) -> Result<EntityMap, SessionError> {
    let model = contents
        .get(path, true, Some(ContentType::Notebook))
        .await
        .map_err(|e| SessionError::Adapter(Box::new(e)))?;
    let doc = model.content.ok_or_else(|| {
        SessionError::Adapter(Box::new(ContentsError::InvalidContent(path.to_string())))
    })?;
    Ok(metadata_of(doc.as_ref()))
}

/// The `metadata` entity of a reflected notebook document (empty when absent).
pub fn metadata_of(doc: &dyn Reflect) -> EntityMap {
    if let ReflectRef::Map(map) = doc.reflect_ref() {
        for (key, value) in map.reflect_iter() {
            if key.reflect_scalar_string().as_deref() == Some(NB_METADATA) {
                if let Some(metadata) = value.reflect_as_any().downcast_ref::<EntityMap>() {
                    return metadata.clone();
                }
            }
        }
    }
    EntityMap::new()
}

/// The `metadata.dynrt` extension entity of a notebook/cell metadata map
/// (empty when absent).
pub fn dynrt_of(metadata: &EntityMap) -> EntityMap {
    metadata
        .get(DYNRT_METADATA)
        .and_then(|value| value.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .unwrap_or_default()
}

/// The union of `metadata.dynrt.expose` lists (notebook-level and cell-level):
/// the fn slugs the backend must expose into the cell scope. Cell-level entries
/// add to (never remove) notebook-level ones — same as the spec's
/// `resolveScope`.
pub fn exposed_slugs(
    notebook_metadata: &EntityMap,
    cell_metadata: Option<&EntityMap>,
) -> Vec<String> {
    let mut slugs: Vec<String> = Vec::new();
    let mut push_from = |metadata: &EntityMap| {
        let dynrt = dynrt_of(metadata);
        if let Some(expose) = dynrt.get(DYNRT_EXPOSE) {
            if let ReflectRef::Sequence(seq) = expose.reflect_ref() {
                for item in seq.reflect_iter() {
                    if let Some(slug) = item.reflect_scalar_string() {
                        if !slugs.contains(&slug) {
                            slugs.push(slug);
                        }
                    }
                }
            }
        }
    };
    push_from(notebook_metadata);
    if let Some(cell_metadata) = cell_metadata {
        push_from(cell_metadata);
    }
    slugs
}
