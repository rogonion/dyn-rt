//! `KernelSpec` ↔ entity conversions for the kernel-registry extension frames
//! (ADR 0018). The wire shape is a plain entity: `{name, display_name,
//! language, metadata, enabled}` — `enabled` is the extension's addition on
//! top of the vanilla kernelspec shape.

use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::domain::models::KernelSpec;
use crate::domain::wire::{CONTENT_NAME, DYNRT_ENABLED, DYNRT_METADATA, DYNRT_SPEC};

/// Render a spec + its enabled flag as the frame entity.
pub fn spec_to_entity(spec: &KernelSpec, enabled: bool) -> EntityMap {
    let mut entity = EntityMap::new();
    entity.insert(CONTENT_NAME, box_reflect(spec.name.clone()));
    entity.insert("display_name", box_reflect(spec.display_name.clone()));
    entity.insert("language", box_reflect(spec.language.clone()));
    entity.insert(DYNRT_METADATA, box_reflect(spec.metadata.clone()));
    entity.insert(DYNRT_ENABLED, box_reflect(enabled));
    entity
}

/// Parse a frame entity back into a `KernelSpec` (the `enabled` flag is NOT
/// part of the spec — callers read it separately via [`DYNRT_ENABLED`]).
pub fn spec_from_entity(entity: &EntityMap) -> Result<KernelSpec, String> {
    let name = entity
        .get(CONTENT_NAME)
        .and_then(|v| v.reflect_scalar_string())
        .ok_or_else(|| format!("{DYNRT_SPEC} entity is missing a string {CONTENT_NAME}"))?;
    let display_name = entity
        .get("display_name")
        .and_then(|v| v.reflect_scalar_string())
        .unwrap_or_else(|| name.clone());
    let language = entity
        .get("language")
        .and_then(|v| v.reflect_scalar_string())
        .unwrap_or_else(|| "rust".to_string());
    let metadata = entity
        .get(DYNRT_METADATA)
        .and_then(|v| v.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .unwrap_or_default();
    Ok(KernelSpec {
        name,
        display_name,
        language,
        metadata,
    })
}
