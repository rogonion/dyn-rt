//! `set`: create or update the value(s) at a JSONPath in a reflected source.
//!
//! Port of go-json's `object.Set` / `recursiveSet` / `getDefaultValueAtPathSegment`
//! / `recursiveDescentSet`. The value being set is coerced into the destination
//! type: when a [`SchemaRuntime`] is given, the converter registry is consulted
//! at each concrete path (closest match first, `try_all` walk, explicit default
//! last); otherwise the default TypeInfo converter runs. Missing intermediate
//! structures (map entries, sequence elements) are created from the
//! destination type's constructor / zero value.
//!
//! Returns the number of values set.

use dyn_rt_jsonpath::{
    PathSegment, PathSelector, RecursiveDescentSegment, RecursiveDescentSegments,
};
use dyn_rt_reflect::{Reflect, ReflectRef, ReflectRefMut, TypeInfo, as_sequence_mut};
use dyn_rt_schema::{ConvertOptions, SchemaRuntime, convert_by_type_info};

use super::{
    convert_path_key, is_root_only, key_matches, resolve_set_index, selector_label, slice_indices,
};
use crate::domain::PathCursor;
use crate::error::ManipulationError;

/// Sets `value` at `segments` in `source`, optionally guided by a schema
/// `runtime` (converter registry) for type coercion. A lone `$`/empty path
/// replaces the source (via `reflect_apply`). Returns how many values were set.
pub async fn set(
    source: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    value: &dyn Reflect,
    runtime: Option<&dyn SchemaRuntime>,
) -> Result<usize, ManipulationError> {
    if is_root_only(segments) {
        source
            .reflect_apply(value)
            .map_err(|err| ManipulationError::ConversionFailed {
                message: format!("set root failed: {err}"),
            })?;
        return Ok(1);
    }

    let mut count = 0usize;
    let mut path: Vec<PathSegment> = Vec::new();
    let cursor = PathCursor::start(segments.0.len());
    if cursor.recursive == cursor.last_recursive {
        linear_set(
            source, segments, &cursor, value, runtime, &mut path, &mut count,
        )
        .await?;
    } else {
        descent_set(
            source, segments, &cursor, value, runtime, &mut path, &mut count,
        )
        .await?;
    }
    Ok(count)
}

/// The concrete JSONPath of the current walk position: root + `path`.
fn concrete_path(path: &[PathSegment]) -> RecursiveDescentSegments {
    let mut group = vec![PathSegment {
        access_strategy: dyn_rt_jsonpath::domain::AccessStrategy::Mixed,
        selector: PathSelector::Root,
    }];
    group.extend_from_slice(path);
    RecursiveDescentSegments(vec![RecursiveDescentSegment(group)])
}

/// Converts `value` for the destination at `path` into an owned value: the
/// converter registry at the concrete path when a runtime is given and has an
/// entry (closest first, `try_all` walk, explicit default last), else the
/// default TypeInfo converter.
async fn convert_owned(
    value: &dyn Reflect,
    path: &[PathSegment],
    runtime: Option<&dyn SchemaRuntime>,
    dest_type_info: &'static TypeInfo,
) -> Result<Box<dyn Reflect>, ManipulationError> {
    let fail = |err: dyn_rt_schema::SchemaError| ManipulationError::ConversionFailed {
        message: format!(
            "convert value into {} failed: {err}",
            dest_type_info.type_name
        ),
    };
    let segments = concrete_path(path);
    match runtime {
        Some(rt) if rt.has_converter_at(&segments, true) => rt
            .convert_at(
                &segments,
                value,
                &ConvertOptions::new().try_all(true).include_default(true),
            )
            .await
            .map_err(fail),
        _ => convert_by_type_info(value, dest_type_info).map_err(fail),
    }
}

/// Converts `value` into `target` in place (apply of the converted value).
///
/// A sequence source written into a sequence target of a different concrete
/// type (e.g. a JSON array into a `Vec<i64>` field) is appended element-wise,
/// each element coerced to the target's element type (the go behavior for
/// setting a cell array into a collection field).
async fn convert_into(
    value: &dyn Reflect,
    target: &mut dyn Reflect,
    path: &[PathSegment],
    runtime: Option<&dyn SchemaRuntime>,
    target_type_info: &'static TypeInfo,
) -> Result<(), ManipulationError> {
    let target_is_sequence = matches!(target.reflect_ref(), ReflectRef::Sequence(_));
    let source_is_sequence = matches!(value.reflect_ref(), ReflectRef::Sequence(_));
    let same_concrete_type = target.reflect_as_any().type_id() == value.reflect_as_any().type_id();
    if target_is_sequence && source_is_sequence && !same_concrete_type {
        let elements: Vec<&dyn Reflect> = match value.reflect_ref() {
            ReflectRef::Sequence(seq) => seq.reflect_iter().collect(),
            _ => Vec::new(),
        };
        let Some(seq) = as_sequence_mut(target) else {
            return Err(ManipulationError::ConversionFailed {
                message: format!(
                    "convert value into {} failed: target is not a mutable sequence",
                    target_type_info.type_name
                ),
            });
        };
        let element_type = seq.reflect_element_type_info();
        for element in elements {
            let converted = convert_owned(element, path, runtime, element_type).await?;
            seq.reflect_push(converted)
                .map_err(|err| ManipulationError::ConversionFailed {
                    message: format!(
                        "append converted element to {} failed: {err}",
                        target_type_info.type_name
                    ),
                })?;
        }
        return Ok(());
    }
    let converted = convert_owned(value, path, runtime, target_type_info).await?;
    target
        .reflect_apply(&*converted)
        .map_err(|err| ManipulationError::ConversionFailed {
            message: format!(
                "convert value into {} failed: {err}",
                target_type_info.type_name
            ),
        })
}

/// Ensures a map entry exists, creating it with a default value when absent.
fn ensure_map_entry(
    map: &mut dyn dyn_rt_reflect::ReflectMap,
    key_ref: &dyn Reflect,
    path: &[PathSegment],
    segment: &PathSegment,
) -> Result<(), ManipulationError> {
    if map.reflect_contains_key(key_ref) {
        return Ok(());
    }
    let _ = (path, segment);
    let default = super::construct_value(map.reflect_value_type_info())
        .or_else(|| map.reflect_zero())
        .ok_or_else(|| ManipulationError::ValueAtPathSegmentInvalid {
            message: "cannot create missing map entry: no default for the value type".to_string(),
        })?;
    map.reflect_set_key(key_ref, default).map_err(|err| {
        ManipulationError::ValueAtPathSegmentInvalid {
            message: format!("create map entry failed: {err}"),
        }
    })
}

/// Linear traversal (no `..`); sets at the current segment.
async fn linear_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
    runtime: Option<&dyn SchemaRuntime>,
    path: &mut Vec<PathSegment>,
    count: &mut usize,
) -> Result<(), ManipulationError> {
    let segment = segments.0[cursor.recursive].0[cursor.collection].clone();
    let label = selector_label(&segment.selector);
    let terminal = cursor.is_terminal(segments);

    // unwrap indirections / Some payloads
    if let Some(inner) = super::unwrap_mut(value) {
        return Box::pin(linear_set(
            inner,
            segments,
            cursor,
            value_to_set,
            runtime,
            path,
            count,
        ))
        .await;
    }
    if matches!(value.reflect_ref(), ReflectRef::Indirection(_)) {
        return Err(ManipulationError::ValueAtPathSegmentInvalid {
            message: format!("cannot create inner value at segment {label}"),
        });
    }
    if matches!(value.reflect_ref(), ReflectRef::Enum(_)) {
        return Err(ManipulationError::ValueAtPathSegmentInvalid {
            message: format!("value nil or invalid at segment {label}"),
        });
    }

    match value.reflect_ref_mut() {
        ReflectRefMut::Map(map) => {
            let value_type = map.reflect_value_type_info();
            match &segment.selector {
                PathSelector::Root => {
                    advance_set(value, segments, cursor, value_to_set, runtime, path, count).await
                }
                PathSelector::Key(key) => {
                    let key_ref = convert_path_key(key, map.reflect_key_type_info())?;
                    ensure_map_entry(map, &*key_ref, path, &segment)?;
                    let entry = map.reflect_get_mut(&*key_ref).ok_or_else(|| {
                        ManipulationError::ValueAtPathSegmentInvalid {
                            message: format!("map entry {key:?} vanished"),
                        }
                    })?;
                    let mut entry_path = path.clone();
                    entry_path.push(segment.clone());
                    if terminal {
                        let entry_type = value_type;
                        let result =
                            convert_into(value_to_set, entry, &entry_path, runtime, entry_type)
                                .await;
                        if result.is_ok() {
                            *count += 1;
                        }
                        result
                    } else {
                        path.push(segment.clone());
                        let result = Box::pin(linear_set(
                            entry,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await;
                        path.pop();
                        result
                    }
                }
                PathSelector::Wildcard => {
                    let keys: Vec<Box<dyn Reflect>> =
                        map.reflect_iter().map(|(k, _)| k.reflect_clone()).collect();
                    for key in keys {
                        ensure_map_entry(map, &*key, path, &segment)?;
                        let Some(entry) = map.reflect_get_mut(&*key) else {
                            continue;
                        };
                        let mut entry_path = path.clone();
                        entry_path.push(segment.clone());
                        if terminal {
                            let entry_type = value_type;
                            if convert_into(value_to_set, entry, &entry_path, runtime, entry_type)
                                .await
                                .is_ok()
                            {
                                *count += 1;
                            }
                        } else {
                            path.push(segment.clone());
                            Box::pin(linear_set(
                                entry,
                                segments,
                                &cursor.next_in_group(),
                                value_to_set,
                                runtime,
                                path,
                                count,
                            ))
                            .await?;
                            path.pop();
                        }
                    }
                    Ok(())
                }
                PathSelector::Union(members) => {
                    for member in members {
                        if let PathSelector::Key(key) = &member.selector {
                            let member_segment = PathSegment {
                                access_strategy: member.access_strategy,
                                selector: PathSelector::Key(key.clone()),
                            };
                            let key_ref = convert_path_key(key, map.reflect_key_type_info())?;
                            ensure_map_entry(map, &*key_ref, path, &member_segment)?;
                            let Some(entry) = map.reflect_get_mut(&*key_ref) else {
                                continue;
                            };
                            let mut entry_path = path.clone();
                            entry_path.push(member_segment.clone());
                            if terminal {
                                let entry_type = value_type;
                                if convert_into(
                                    value_to_set,
                                    entry,
                                    &entry_path,
                                    runtime,
                                    entry_type,
                                )
                                .await
                                .is_ok()
                                {
                                    *count += 1;
                                }
                            } else {
                                path.push(member_segment.clone());
                                Box::pin(linear_set(
                                    entry,
                                    segments,
                                    &cursor.next_in_group(),
                                    value_to_set,
                                    runtime,
                                    path,
                                    count,
                                ))
                                .await?;
                                path.pop();
                            }
                        }
                    }
                    Ok(())
                }
                _ => Err(ManipulationError::PathSegmentInvalid {
                    message: format!("segment {label} unsupported for kind map"),
                }),
            }
        }
        ReflectRefMut::Sequence(sequence) => match &segment.selector {
            PathSelector::Root => {
                advance_set(value, segments, cursor, value_to_set, runtime, path, count).await
            }
            PathSelector::Index(index) => {
                // unlike get, a set index may be past the end (expansion)
                let idx = resolve_set_index(*index, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    segment: &segment,
                    terminal,
                    count,
                };
                set_sequence_index(sequence, idx, &mut walk).await
            }
            PathSelector::Wildcard => {
                let len = sequence.reflect_length();
                let indices: Vec<usize> = (0..len).collect();
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    segment: &segment,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk).await
            }
            PathSelector::Union(members) => {
                // index (incl. negative), slice and wildcard members
                let indices = super::union_member_indices(members, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    segment: &segment,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk).await
            }
            PathSelector::Slice(slice) => {
                let indices = slice_indices(slice, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    segment: &segment,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk).await
            }
            _ => Err(ManipulationError::PathSegmentInvalid {
                message: format!("segment {label} unsupported for kind sequence"),
            }),
        },
        ReflectRefMut::Struct(structure) => match &segment.selector {
            PathSelector::Root => {
                advance_set(value, segments, cursor, value_to_set, runtime, path, count).await
            }
            // keys by name; non-negative indices by positional field name
            // (tuples are struct-shaped, so `$[1]` sets tuple element "1")
            PathSelector::Key(_) | PathSelector::Index(_) => {
                let field_type =
                    super::struct_field_type_info_by_selector(&*structure, &segment.selector)
                        .ok_or_else(|| ManipulationError::ValueAtPathSegmentInvalid {
                            message: format!("no type info for struct field {label}"),
                        })?;
                let Some(field) = super::struct_field_by_selector_mut(structure, &segment.selector)
                else {
                    return Err(ManipulationError::ValueAtPathSegmentInvalid {
                        message: format!("struct field {label} not found"),
                    });
                };
                let mut field_path = path.clone();
                field_path.push(segment.clone());
                if terminal {
                    let result =
                        convert_into(value_to_set, field, &field_path, runtime, field_type).await;
                    if result.is_ok() {
                        *count += 1;
                    }
                    result
                } else {
                    path.push(segment.clone());
                    let result = Box::pin(linear_set(
                        field,
                        segments,
                        &cursor.next_in_group(),
                        value_to_set,
                        runtime,
                        path,
                        count,
                    ))
                    .await;
                    path.pop();
                    result
                }
            }
            PathSelector::Wildcard => {
                let infos = structure.reflect_field_infos();
                for (index, info) in infos.iter().enumerate() {
                    let Some(field) = structure.reflect_field_at_mut(index) else {
                        continue;
                    };
                    let mut field_path = path.clone();
                    field_path.push(segment.clone());
                    if terminal {
                        if convert_into(value_to_set, field, &field_path, runtime, info.type_info)
                            .await
                            .is_ok()
                        {
                            *count += 1;
                        }
                    } else {
                        path.push(segment.clone());
                        Box::pin(linear_set(
                            field,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await?;
                        path.pop();
                    }
                }
                Ok(())
            }
            PathSelector::Union(members) => {
                for member in members {
                    // keys by name, indices by positional field name (tuples)
                    if matches!(
                        &member.selector,
                        PathSelector::Key(_) | PathSelector::Index(_)
                    ) {
                        let field_type = super::struct_field_type_info_by_selector(
                            &*structure,
                            &member.selector,
                        );
                        let Some(field) =
                            super::struct_field_by_selector_mut(structure, &member.selector)
                        else {
                            continue;
                        };
                        let mut field_path = path.clone();
                        field_path.push(segment.clone());
                        if terminal {
                            if let Some(info) = field_type {
                                if convert_into(value_to_set, field, &field_path, runtime, info)
                                    .await
                                    .is_ok()
                                {
                                    *count += 1;
                                }
                            }
                        } else {
                            path.push(segment.clone());
                            Box::pin(linear_set(
                                field,
                                segments,
                                &cursor.next_in_group(),
                                value_to_set,
                                runtime,
                                path,
                                count,
                            ))
                            .await?;
                            path.pop();
                        }
                    }
                }
                Ok(())
            }
            _ => Err(ManipulationError::PathSegmentInvalid {
                message: format!("segment {label} unsupported for kind struct"),
            }),
        },
        other => Err(ManipulationError::PathSegmentInvalid {
            message: format!(
                "segment {label} unsupported for kind {}",
                super::kind_label_mut(&other)
            ),
        }),
    }
}

/// Walk state shared by the sequence setters — bundled so the helpers stay
/// under the arity lint while keeping the go-style explicit parameter flow.
struct SetWalk<'a> {
    segments: &'a RecursiveDescentSegments,
    cursor: &'a PathCursor,
    value_to_set: &'a dyn Reflect,
    runtime: Option<&'a dyn SchemaRuntime>,
    path: &'a mut Vec<PathSegment>,
    segment: &'a PathSegment,
    terminal: bool,
    count: &'a mut usize,
}

/// Sets one sequence index: replaces in place, pushes at the end, or expands
/// with defaults up to the index (go's "set slice index with expansion").
async fn set_sequence_index(
    sequence: &mut dyn dyn_rt_reflect::ReflectSequence,
    idx: usize,
    walk: &mut SetWalk<'_>,
) -> Result<(), ManipulationError> {
    let element_type = sequence.reflect_element_type_info();
    let mut index_path = walk.path.clone();
    index_path.push(walk.segment.clone());

    // expand with defaults when the index is past the end
    while sequence.reflect_length() <= idx {
        let default = super::construct_value(element_type).ok_or_else(|| {
            ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("cannot expand sequence to index {idx}: no default element"),
            }
        })?;
        sequence.reflect_push(default).map_err(|err| {
            ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("expand sequence failed: {err}"),
            }
        })?;
    }

    if walk.terminal {
        let converted =
            convert_owned(walk.value_to_set, &index_path, walk.runtime, element_type).await?;
        sequence.reflect_set_index(idx, converted).map_err(|err| {
            ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("set index {idx} failed: {err}"),
            }
        })?;
        *walk.count += 1;
        Ok(())
    } else {
        let Some(element) = sequence.reflect_get(idx) else {
            return Err(ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("index {idx} out of range after expansion"),
            });
        };
        let mut owned = element.reflect_clone();
        walk.path.push(walk.segment.clone());
        let result = Box::pin(linear_set(
            &mut *owned,
            walk.segments,
            &walk.cursor.next_in_group(),
            walk.value_to_set,
            walk.runtime,
            walk.path,
            walk.count,
        ))
        .await;
        walk.path.pop();
        sequence.reflect_set_index(idx, owned).map_err(|err| {
            ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("write back index {idx} failed: {err}"),
            }
        })?;
        result
    }
}

/// Sets each selected sequence index.
async fn set_sequence_indices(
    sequence: &mut dyn dyn_rt_reflect::ReflectSequence,
    indices: Vec<usize>,
    walk: &mut SetWalk<'_>,
) -> Result<(), ManipulationError> {
    for idx in indices {
        set_sequence_index(sequence, idx, walk).await?;
    }
    Ok(())
}

/// Advances past the current (root) segment.
async fn advance_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
    runtime: Option<&dyn SchemaRuntime>,
    path: &mut Vec<PathSegment>,
    count: &mut usize,
) -> Result<(), ManipulationError> {
    if cursor.is_terminal(segments) {
        value
            .reflect_apply(value_to_set)
            .map_err(|err| ManipulationError::ConversionFailed {
                message: format!("set root failed: {err}"),
            })?;
        *count += 1;
        Ok(())
    } else if cursor.is_group_end(segments) {
        Box::pin(descent_set(
            value,
            segments,
            &cursor.next_group(),
            value_to_set,
            runtime,
            path,
            count,
        ))
        .await
    } else {
        Box::pin(linear_set(
            value,
            segments,
            &cursor.next_in_group(),
            value_to_set,
            runtime,
            path,
            count,
        ))
        .await
    }
}

/// Recursive descent (`..`) set: applies the rest of the path at every level
/// where the search key matches, and keeps descending into all children.
async fn descent_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
    runtime: Option<&dyn SchemaRuntime>,
    path: &mut Vec<PathSegment>,
    count: &mut usize,
) -> Result<(), ManipulationError> {
    let segment = segments.0[cursor.recursive].0[cursor.collection].clone();
    let label = selector_label(&segment.selector);

    if let Some(inner) = super::unwrap_mut(value) {
        return Box::pin(descent_set(
            inner,
            segments,
            cursor,
            value_to_set,
            runtime,
            path,
            count,
        ))
        .await;
    }
    if matches!(
        value.reflect_ref(),
        ReflectRef::Indirection(_) | ReflectRef::Enum(_)
    ) {
        return Err(ManipulationError::ValueAtPathSegmentInvalid {
            message: format!("value nil or invalid at recursive descent {label}"),
        });
    }

    let key = match &segment.selector {
        PathSelector::Root => {
            return Box::pin(linear_set(
                value,
                segments,
                cursor,
                value_to_set,
                runtime,
                path,
                count,
            ))
            .await;
        }
        PathSelector::Key(key) => key.clone(),
        _ => {
            return Err(ManipulationError::PathSegmentInvalid {
                message: format!("recursive descent search segment {label} is not a key"),
            });
        }
    };

    match value.reflect_ref_mut() {
        ReflectRefMut::Map(map) => {
            let value_type = map.reflect_value_type_info();
            let keys: Vec<Box<dyn Reflect>> =
                map.reflect_iter().map(|(k, _)| k.reflect_clone()).collect();
            for map_key in keys {
                let matches = key_matches(&*map_key, &key);
                if matches {
                    // ensure the entry exists before descending/setting into it
                    ensure_map_entry(map, &*map_key, path, &segment)?;
                }
                let Some(entry) = map.reflect_get_mut(&*map_key) else {
                    continue;
                };
                if matches {
                    path.push(segment.clone());
                    if cursor.is_terminal(segments) {
                        let entry_type = value_type;
                        let entry_path = path.clone();
                        let result =
                            convert_into(value_to_set, entry, &entry_path, runtime, entry_type)
                                .await;
                        if result.is_ok() {
                            *count += 1;
                        }
                        path.pop();
                        result?;
                    } else if cursor.is_group_end(segments) {
                        let result = Box::pin(descent_set(
                            entry,
                            segments,
                            &cursor.next_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await;
                        path.pop();
                        result?;
                    } else {
                        let result = Box::pin(linear_set(
                            entry,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await;
                        path.pop();
                        result?;
                    }
                }
                // keep descending into the entry at the same level
                if !matches || !cursor.is_terminal(segments) {
                    let Some(entry) = map.reflect_get_mut(&*map_key) else {
                        continue;
                    };
                    Box::pin(descent_set(
                        entry,
                        segments,
                        cursor,
                        value_to_set,
                        runtime,
                        path,
                        count,
                    ))
                    .await?;
                }
            }
            Ok(())
        }
        ReflectRefMut::Sequence(sequence) => {
            let len = sequence.reflect_length();
            for idx in 0..len {
                let Some(element) = sequence.reflect_get(idx) else {
                    continue;
                };
                let mut owned = element.reflect_clone();
                Box::pin(descent_set(
                    &mut *owned,
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    count,
                ))
                .await?;
                sequence.reflect_set_index(idx, owned).map_err(|err| {
                    ManipulationError::ValueAtPathSegmentInvalid {
                        message: format!("write back index {idx} failed: {err}"),
                    }
                })?;
            }
            Ok(())
        }
        ReflectRefMut::Struct(structure) => {
            let field_count = structure.reflect_field_count();
            for index in 0..field_count {
                let info = structure.reflect_field_infos()[index];
                let Some(field) = structure.reflect_field_at_mut(index) else {
                    continue;
                };
                if info.name == key {
                    path.push(segment.clone());
                    if cursor.is_terminal(segments) {
                        let result =
                            convert_into(value_to_set, field, path, runtime, info.type_info).await;
                        path.pop();
                        if result.is_ok() {
                            *count += 1;
                        }
                        result?;
                    } else if cursor.is_group_end(segments) {
                        let result = Box::pin(descent_set(
                            field,
                            segments,
                            &cursor.next_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await;
                        path.pop();
                        result?;
                    } else {
                        let result = Box::pin(linear_set(
                            field,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            runtime,
                            path,
                            count,
                        ))
                        .await;
                        path.pop();
                        result?;
                    }
                }
                Box::pin(descent_set(
                    field,
                    segments,
                    cursor,
                    value_to_set,
                    runtime,
                    path,
                    count,
                ))
                .await?;
            }
            Ok(())
        }
        other => Err(ManipulationError::ValueAtPathSegmentInvalid {
            message: format!(
                "unsupported value at recursive descent search segment {label} (kind {})",
                super::kind_label_mut(&other)
            ),
        }),
    }
}
