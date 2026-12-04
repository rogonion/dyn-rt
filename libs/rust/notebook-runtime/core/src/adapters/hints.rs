//! Routing-hint stamping (ADR 0011): copy the reference's OPTIONAL routing
//! hint props (`sources` / `contents` / `kernels` / `tags` / `capabilities` /
//! `language`) into a `metadata.dynrt` map, so the hints travel with the
//! resolved cell all the way to `execute`. Used by the sources
//! (`FnSource`, `CellRefSource`, …) and by the composed runtime itself.

use dyn_rt_reflect::Reflect;

use crate::adapters::keys::{
    REF_CAPABILITIES, REF_CONTENTS, REF_KERNELS, REF_LANGUAGE, REF_SOURCES, REF_TAGS,
};
use crate::domain::EntityMap;
use crate::domain::nbformat::{
    CELL_METADATA, DYNRT_CAPABILITIES, DYNRT_CONTENTS, DYNRT_KERNELS, DYNRT_LANGUAGE,
    DYNRT_METADATA, DYNRT_SOURCES, DYNRT_TAGS,
};

/// Extract a `Vec<String>` prop from an entity (hints, schemes, tags, …).
pub(crate) fn str_vec(value: Option<&dyn Reflect>) -> Vec<String> {
    value
        .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
        .cloned()
        .unwrap_or_default()
}

/// The cell's `metadata.dynrt` entity, if present.
pub(crate) fn dynrt_of(cell: &EntityMap) -> Option<EntityMap> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .cloned()
}

/// Copy the reference's routing hints into the `dynrt` entity map.
pub fn stamp_reference_hints(dynrt: &mut EntityMap, reference: &EntityMap) {
    for (ref_key, dynrt_key) in [
        (REF_SOURCES, DYNRT_SOURCES),
        (REF_CONTENTS, DYNRT_CONTENTS),
        (REF_KERNELS, DYNRT_KERNELS),
        (REF_TAGS, DYNRT_TAGS),
        (REF_CAPABILITIES, DYNRT_CAPABILITIES),
        (REF_LANGUAGE, DYNRT_LANGUAGE),
    ] {
        if let Some(hints) = reference.get(ref_key) {
            dynrt.insert(dynrt_key, hints.reflect_clone());
        }
    }
}

/// Copy the reference's routing hints into the CELL's `metadata.dynrt` (the
/// cell-level form, used by the routing registries after `retrieve`).
pub(crate) fn stamp_hints(cell: &mut EntityMap, reference: &EntityMap) {
    let mut dynrt = dynrt_of(cell).unwrap_or_default();
    stamp_reference_hints(&mut dynrt, reference);
    for (key, value) in dynrt.iter() {
        crate::domain::nbformat::set_dynrt(cell, key, value.reflect_clone());
    }
}
