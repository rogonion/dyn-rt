//! Tree walks (ADR 0014): the STATIC recursive walk over collection kinds is
//! preserved — only the per-node dispatch goes through the JSONPath registry.
//! `validate_tree` walks the data and runs `SchemaRuntime::validate_at` at each
//! concrete path (aggregating errors); `convert_tree` converts children
//! bottom-up (assembling a converted copy of each collection) and then runs
//! `convert_at` at the node's own path when an entry matches (pass-through
//! otherwise).

use std::future::Future;
use std::pin::Pin;

use dyn_rt_path::domain::{
    AccessStrategy, PathSegment, PathSelector, RecursiveDescentSegment, RecursiveDescentSegments,
};
use dyn_rt_reflect::{
    Reflect, ReflectRef, as_enum_mut, as_indirection_mut, as_map_mut, as_sequence_mut,
    as_struct_mut,
};
use dyn_rt_shared::Value;

use crate::domain::{ConvertOptions, SchemaRuntime, ValidateOptions, ValidationOutcome};
use crate::error::SchemaError;

/// Boxed future (the walks recurse over the data structure, mirroring it, so
/// the async fns are boxed — non-Send, like the notebook-runtime ports).
type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Append one segment to the last descent group of `root` (the child path).
fn child_path(
    root: &RecursiveDescentSegments,
    access: AccessStrategy,
    selector: PathSelector,
) -> RecursiveDescentSegments {
    let mut out = root.clone();
    let segment = PathSegment {
        access_strategy: access,
        selector,
    };
    match out.0.last_mut() {
        Some(group) => group.0.push(segment),
        None => out.0.push(RecursiveDescentSegment(vec![segment])),
    }
    out
}

/// String form of a map key (`String` or `Value::String`), when it is one.
fn key_to_string(key: &dyn Reflect) -> Option<String> {
    if let Some(string) = key.reflect_as_any().downcast_ref::<String>() {
        return Some(string.clone());
    }
    if let Some(Value::String(string)) = key.reflect_as_any().downcast_ref::<Value>() {
        return Some(string.clone());
    }
    None
}

/// Validate `data` and all its descendants: at each node, `validate_at` runs
/// the registry step for the node's concrete path; collection kinds recurse.
pub fn validate_tree<'a>(
    runtime: &'a dyn SchemaRuntime,
    data: &'a dyn Reflect,
    root: &'a RecursiveDescentSegments,
    options: &'a ValidateOptions,
) -> BoxFuture<'a, Result<ValidationOutcome, SchemaError>> {
    Box::pin(async move {
        let mut outcome = runtime.validate_at(root, data, options).await?;
        collect_validation(runtime, data, root, options, &mut outcome).await?;
        Ok(outcome)
    })
}

fn collect_validation<'a>(
    runtime: &'a dyn SchemaRuntime,
    data: &'a dyn Reflect,
    path: &'a RecursiveDescentSegments,
    options: &'a ValidateOptions,
    outcome: &'a mut ValidationOutcome,
) -> BoxFuture<'a, Result<(), SchemaError>> {
    Box::pin(async move {
        match data.reflect_ref() {
            ReflectRef::Map(map) => {
                let entries: Vec<(String, &dyn Reflect)> = map
                    .reflect_iter()
                    .filter_map(|(key, value)| key_to_string(key).map(|k| (k, value)))
                    .collect();
                for (key, value) in entries {
                    let child = child_path(path, AccessStrategy::Named, PathSelector::Key(key));
                    let mut child_outcome = runtime.validate_at(&child, value, options).await?;
                    collect_validation(runtime, value, &child, options, &mut child_outcome).await?;
                    outcome.errors.extend(child_outcome.errors);
                }
            }
            ReflectRef::Sequence(seq) => {
                let items: Vec<&dyn Reflect> = seq.reflect_iter().collect();
                for (index, value) in items.into_iter().enumerate() {
                    let child = child_path(
                        path,
                        AccessStrategy::Positional,
                        PathSelector::Index(index as isize),
                    );
                    let mut child_outcome = runtime.validate_at(&child, value, options).await?;
                    collect_validation(runtime, value, &child, options, &mut child_outcome).await?;
                    outcome.errors.extend(child_outcome.errors);
                }
            }
            ReflectRef::Struct(structure) => {
                let fields: Vec<(&'static str, &dyn Reflect)> = structure
                    .reflect_field_infos()
                    .iter()
                    .filter_map(|info| {
                        structure
                            .reflect_field(info.name)
                            .map(|value| (info.name, value))
                    })
                    .collect();
                for (name, value) in fields {
                    let child = child_path(
                        path,
                        AccessStrategy::Named,
                        PathSelector::Key(name.to_string()),
                    );
                    let mut child_outcome = runtime.validate_at(&child, value, options).await?;
                    collect_validation(runtime, value, &child, options, &mut child_outcome).await?;
                    outcome.errors.extend(child_outcome.errors);
                }
            }
            ReflectRef::Indirection(indirection) => {
                if let Some(inner) = indirection.reflect_inner_ref() {
                    // the inner shares the node's path (no new segment)
                    let mut child_outcome = runtime.validate_at(path, inner, options).await?;
                    collect_validation(runtime, inner, path, options, &mut child_outcome).await?;
                    outcome.errors.extend(child_outcome.errors);
                }
            }
            ReflectRef::Enum(enumeration) => {
                if let Some(payload) = enumeration.reflect_active_variant_payload() {
                    let child = child_path(
                        path,
                        AccessStrategy::Named,
                        PathSelector::Key(enumeration.reflect_active_variant().to_string()),
                    );
                    let mut child_outcome = runtime.validate_at(&child, payload, options).await?;
                    collect_validation(runtime, payload, &child, options, &mut child_outcome)
                        .await?;
                    outcome.errors.extend(child_outcome.errors);
                }
            }
            _ => {}
        }
        Ok(())
    })
}

/// Convert `value` and all its descendants bottom-up: children are converted
/// first and assembled into a converted copy of the collection; then the
/// node's own path is converted via `convert_at` WHEN an entry matches
/// (otherwise the assembled copy passes through unchanged).
pub fn convert_tree<'a>(
    runtime: &'a dyn SchemaRuntime,
    value: &'a dyn Reflect,
    root: &'a RecursiveDescentSegments,
    options: &'a ConvertOptions,
) -> BoxFuture<'a, Result<Box<dyn Reflect>, SchemaError>> {
    Box::pin(async move {
        let assembled = match value.reflect_ref() {
            ReflectRef::Map(map) => {
                let entries: Vec<(Box<dyn Reflect>, &dyn Reflect)> = map
                    .reflect_iter()
                    .map(|(key, value)| (key.reflect_clone(), value))
                    .collect();
                let mut clone = value.reflect_clone();
                if let Some(map_mut) = as_map_mut(&mut *clone) {
                    for (key, child) in entries {
                        let key_string = key_to_string(&key);
                        let child_path_value = match &key_string {
                            Some(k) => child_path(
                                root,
                                AccessStrategy::Named,
                                PathSelector::Key(k.clone()),
                            ),
                            None => root.clone(),
                        };
                        let converted =
                            convert_tree(runtime, child, &child_path_value, options).await?;
                        map_mut.reflect_set_key(&*key, converted).map_err(|err| {
                            SchemaError::ExecutionFailed {
                                path: root.to_string(),
                                message: format!("assemble converted map entry failed: {err}"),
                            }
                        })?;
                    }
                }
                clone
            }
            ReflectRef::Sequence(seq) => {
                let items: Vec<&dyn Reflect> = seq.reflect_iter().collect();
                let mut clone = value.reflect_clone();
                if let Some(seq_mut) = as_sequence_mut(&mut *clone) {
                    for (index, item) in items.into_iter().enumerate() {
                        let child = child_path(
                            root,
                            AccessStrategy::Positional,
                            PathSelector::Index(index as isize),
                        );
                        let converted = convert_tree(runtime, item, &child, options).await?;
                        seq_mut.reflect_set_index(index, converted).map_err(|err| {
                            SchemaError::ExecutionFailed {
                                path: root.to_string(),
                                message: format!(
                                    "assemble converted sequence element failed: {err}"
                                ),
                            }
                        })?;
                    }
                }
                clone
            }
            ReflectRef::Struct(structure) => {
                let fields: Vec<(&'static str, &dyn Reflect)> = structure
                    .reflect_field_infos()
                    .iter()
                    .filter_map(|info| {
                        structure
                            .reflect_field(info.name)
                            .map(|value| (info.name, value))
                    })
                    .collect();
                let mut clone = value.reflect_clone();
                if let Some(struct_mut) = as_struct_mut(&mut *clone) {
                    for (name, field) in fields {
                        let child = child_path(
                            root,
                            AccessStrategy::Named,
                            PathSelector::Key(name.to_string()),
                        );
                        let converted = convert_tree(runtime, field, &child, options).await?;
                        if let Some(target) = struct_mut.reflect_field_mut(name) {
                            target.reflect_apply(&*converted).map_err(|err| {
                                SchemaError::ExecutionFailed {
                                    path: root.to_string(),
                                    message: format!(
                                        "apply converted field '{name}' failed: {err}"
                                    ),
                                }
                            })?;
                        }
                    }
                }
                clone
            }
            ReflectRef::Indirection(indirection) => {
                if let Some(inner) = indirection.reflect_inner_ref() {
                    let converted = convert_tree(runtime, inner, root, options).await?;
                    let mut clone = value.reflect_clone();
                    if let Some(indirection_mut) = as_indirection_mut(&mut *clone) {
                        indirection_mut
                            .reflect_set_inner(converted)
                            .map_err(|err| SchemaError::ExecutionFailed {
                                path: root.to_string(),
                                message: format!("set converted inner failed: {err}"),
                            })?;
                    }
                    clone
                } else {
                    value.reflect_clone()
                }
            }
            ReflectRef::Enum(enumeration) => {
                if let Some(payload) = enumeration.reflect_active_variant_payload() {
                    let child = child_path(
                        root,
                        AccessStrategy::Named,
                        PathSelector::Key(enumeration.reflect_active_variant().to_string()),
                    );
                    let converted = convert_tree(runtime, payload, &child, options).await?;
                    let mut clone = value.reflect_clone();
                    if let Some(enum_mut) = as_enum_mut(&mut *clone) {
                        if let Some(payload_mut) = enum_mut.reflect_active_variant_payload_mut() {
                            payload_mut.reflect_apply(&*converted).map_err(|err| {
                                SchemaError::ExecutionFailed {
                                    path: root.to_string(),
                                    message: format!("apply converted enum payload failed: {err}"),
                                }
                            })?;
                        }
                    }
                    clone
                } else {
                    value.reflect_clone()
                }
            }
            _ => value.reflect_clone(),
        };
        // the node's own registry step: only when an entry matches (else pass-through)
        if runtime.has_converter_at(root, options.include_default) {
            runtime.convert_at(root, &assembled, options).await
        } else {
            Ok(assembled)
        }
    })
}
