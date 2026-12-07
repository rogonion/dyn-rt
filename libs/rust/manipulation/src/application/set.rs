//! `set`: create or update the value(s) at a JSONPath in a reflected source.
//!
//! Port of go-json's `object.Set` / `recursiveSet` / `getDefaultValueAtPathSegment`
//! / `recursiveDescentSet`. Manipulation does NO conversion (that is the schema
//! layer's job): the value is applied onto the destination as-is via
//! `reflect_apply`, and a type mismatch is an error. Missing intermediate
//! structures (map entries, sequence elements) are created from the
//! destination type's constructor / zero value.
//!
//! Returns the number of values set.

use dyn_rt_jsonpath::{PathSelector, RecursiveDescentSegments};
use dyn_rt_reflect::{Reflect, ReflectRef, ReflectRefMut};

use super::{
    is_root_only, key_matches, path_key_ref, resolve_set_index, selector_label, slice_indices,
};
use crate::domain::PathCursor;
use crate::error::ManipulationError;

/// Sets `value` at `segments` in `source`, applying it as-is (no conversion).
/// A lone `$`/empty path replaces the source (via `reflect_apply`). Returns
/// how many values were set.
pub fn set(
    source: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    value: &dyn Reflect,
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
    let cursor = PathCursor::start(segments.0.len());
    if cursor.recursive == cursor.last_recursive {
        linear_set(source, segments, &cursor, value, &mut count)?;
    } else {
        descent_set(source, segments, &cursor, value, &mut count)?;
    }
    Ok(count)
}

/// Applies `value` onto `target` as-is (no conversion): a type mismatch is a
/// `ConversionFailed` error.
fn apply_value(value: &dyn Reflect, target: &mut dyn Reflect) -> Result<(), ManipulationError> {
    target
        .reflect_apply(value)
        .map_err(|err| ManipulationError::ConversionFailed {
            message: format!(
                "apply value onto {} failed: {err}",
                target.reflect_type_name()
            ),
        })
}

/// Ensures a map entry exists, creating it with a default value when absent.
fn ensure_map_entry(
    map: &mut dyn dyn_rt_reflect::ReflectMap,
    key_ref: &dyn Reflect,
) -> Result<(), ManipulationError> {
    if map.reflect_contains_key(key_ref) {
        return Ok(());
    }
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
fn linear_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
    count: &mut usize,
) -> Result<(), ManipulationError> {
    let segment = segments.0[cursor.recursive].0[cursor.collection].clone();
    let label = selector_label(&segment.selector);
    let terminal = cursor.is_terminal(segments);

    // unwrap indirections / Some payloads
    if let Some(inner) = super::unwrap_mut(value) {
        return linear_set(inner, segments, cursor, value_to_set, count);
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
        ReflectRefMut::Map(map) => match &segment.selector {
            PathSelector::Root => advance_set(value, segments, cursor, value_to_set, count),
            PathSelector::Key(key) => {
                let key_ref = path_key_ref(key);
                ensure_map_entry(map, &*key_ref)?;
                let entry = map.reflect_get_mut(&*key_ref).ok_or_else(|| {
                    ManipulationError::ValueAtPathSegmentInvalid {
                        message: format!("map entry {key:?} vanished"),
                    }
                })?;
                if terminal {
                    let result = apply_value(value_to_set, entry);
                    if result.is_ok() {
                        *count += 1;
                    }
                    result
                } else {
                    linear_set(
                        entry,
                        segments,
                        &cursor.next_in_group(),
                        value_to_set,
                        count,
                    )
                }
            }
            PathSelector::Wildcard => {
                let keys: Vec<Box<dyn Reflect>> =
                    map.reflect_iter().map(|(k, _)| k.reflect_clone()).collect();
                for key in keys {
                    ensure_map_entry(map, &*key)?;
                    let Some(entry) = map.reflect_get_mut(&*key) else {
                        continue;
                    };
                    if terminal {
                        if apply_value(value_to_set, entry).is_ok() {
                            *count += 1;
                        }
                    } else {
                        linear_set(
                            entry,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            count,
                        )?;
                    }
                }
                Ok(())
            }
            PathSelector::Union(members) => {
                for member in members {
                    if let PathSelector::Key(key) = &member.selector {
                        let key_ref = path_key_ref(key);
                        ensure_map_entry(map, &*key_ref)?;
                        let Some(entry) = map.reflect_get_mut(&*key_ref) else {
                            continue;
                        };
                        if terminal {
                            if apply_value(value_to_set, entry).is_ok() {
                                *count += 1;
                            }
                        } else {
                            linear_set(
                                entry,
                                segments,
                                &cursor.next_in_group(),
                                value_to_set,
                                count,
                            )?;
                        }
                    }
                }
                Ok(())
            }
            _ => Err(ManipulationError::PathSegmentInvalid {
                message: format!("segment {label} unsupported for kind map"),
            }),
        },
        ReflectRefMut::Sequence(sequence) => match &segment.selector {
            PathSelector::Root => advance_set(value, segments, cursor, value_to_set, count),
            PathSelector::Index(index) => {
                // unlike get, a set index may be past the end (expansion)
                let idx = resolve_set_index(*index, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    terminal,
                    count,
                };
                set_sequence_index(sequence, idx, &mut walk)
            }
            PathSelector::Wildcard => {
                let len = sequence.reflect_length();
                let indices: Vec<usize> = (0..len).collect();
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk)
            }
            PathSelector::Union(members) => {
                // index (incl. negative), slice and wildcard members
                let indices = super::union_member_indices(members, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk)
            }
            PathSelector::Slice(slice) => {
                let indices = slice_indices(slice, sequence.reflect_length())?;
                let mut walk = SetWalk {
                    segments,
                    cursor,
                    value_to_set,
                    terminal,
                    count,
                };
                set_sequence_indices(sequence, indices, &mut walk)
            }
            _ => Err(ManipulationError::PathSegmentInvalid {
                message: format!("segment {label} unsupported for kind sequence"),
            }),
        },
        ReflectRefMut::Struct(structure) => match &segment.selector {
            PathSelector::Root => advance_set(value, segments, cursor, value_to_set, count),
            // keys by name; non-negative indices by positional field name
            // (tuples are struct-shaped, so `$[1]` sets tuple element "1")
            PathSelector::Key(_) | PathSelector::Index(_) => {
                let Some(field) = super::struct_field_by_selector_mut(structure, &segment.selector)
                else {
                    return Err(ManipulationError::ValueAtPathSegmentInvalid {
                        message: format!("struct field {label} not found"),
                    });
                };
                if terminal {
                    let result = apply_value(value_to_set, field);
                    if result.is_ok() {
                        *count += 1;
                    }
                    result
                } else {
                    linear_set(
                        field,
                        segments,
                        &cursor.next_in_group(),
                        value_to_set,
                        count,
                    )
                }
            }
            PathSelector::Wildcard => {
                let infos = structure.reflect_field_infos();
                for index in 0..infos.len() {
                    let Some(field) = structure.reflect_field_at_mut(index) else {
                        continue;
                    };
                    if terminal {
                        if apply_value(value_to_set, field).is_ok() {
                            *count += 1;
                        }
                    } else {
                        linear_set(
                            field,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            count,
                        )?;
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
                        let Some(field) =
                            super::struct_field_by_selector_mut(structure, &member.selector)
                        else {
                            continue;
                        };
                        if terminal {
                            if apply_value(value_to_set, field).is_ok() {
                                *count += 1;
                            }
                        } else {
                            linear_set(
                                field,
                                segments,
                                &cursor.next_in_group(),
                                value_to_set,
                                count,
                            )?;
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
    terminal: bool,
    count: &'a mut usize,
}

/// Sets one sequence index: replaces in place, pushes at the end, or expands
/// with defaults up to the index (go's "set slice index with expansion").
fn set_sequence_index(
    sequence: &mut dyn dyn_rt_reflect::ReflectSequence,
    idx: usize,
    walk: &mut SetWalk<'_>,
) -> Result<(), ManipulationError> {
    let element_type = sequence.reflect_element_type_info();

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
        let owned_value = walk.value_to_set.reflect_clone();
        sequence
            .reflect_set_index(idx, owned_value)
            .map_err(|err| ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("set index {idx} failed: {err}"),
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
        let result = linear_set(
            &mut *owned,
            walk.segments,
            &walk.cursor.next_in_group(),
            walk.value_to_set,
            walk.count,
        );
        sequence.reflect_set_index(idx, owned).map_err(|err| {
            ManipulationError::ValueAtPathSegmentInvalid {
                message: format!("write back index {idx} failed: {err}"),
            }
        })?;
        result
    }
}

/// Sets each selected sequence index.
fn set_sequence_indices(
    sequence: &mut dyn dyn_rt_reflect::ReflectSequence,
    indices: Vec<usize>,
    walk: &mut SetWalk<'_>,
) -> Result<(), ManipulationError> {
    for idx in indices {
        set_sequence_index(sequence, idx, walk)?;
    }
    Ok(())
}

/// Advances past the current (root) segment.
fn advance_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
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
        descent_set(value, segments, &cursor.next_group(), value_to_set, count)
    } else {
        linear_set(
            value,
            segments,
            &cursor.next_in_group(),
            value_to_set,
            count,
        )
    }
}

/// Recursive descent (`..`) set: applies the rest of the path at every level
/// where the search key matches, and keeps descending into all children.
fn descent_set(
    value: &mut dyn Reflect,
    segments: &RecursiveDescentSegments,
    cursor: &PathCursor,
    value_to_set: &dyn Reflect,
    count: &mut usize,
) -> Result<(), ManipulationError> {
    let segment = segments.0[cursor.recursive].0[cursor.collection].clone();
    let label = selector_label(&segment.selector);

    if let Some(inner) = super::unwrap_mut(value) {
        return descent_set(inner, segments, cursor, value_to_set, count);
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
            return linear_set(value, segments, cursor, value_to_set, count);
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
            let keys: Vec<Box<dyn Reflect>> =
                map.reflect_iter().map(|(k, _)| k.reflect_clone()).collect();
            for map_key in keys {
                let matches = key_matches(&*map_key, &key);
                if matches {
                    // ensure the entry exists before descending/setting into it
                    ensure_map_entry(map, &*map_key)?;
                }
                let Some(entry) = map.reflect_get_mut(&*map_key) else {
                    continue;
                };
                if matches {
                    if cursor.is_terminal(segments) {
                        let result = apply_value(value_to_set, entry);
                        if result.is_ok() {
                            *count += 1;
                        }
                        result?;
                    } else if cursor.is_group_end(segments) {
                        descent_set(entry, segments, &cursor.next_group(), value_to_set, count)?;
                    } else {
                        linear_set(
                            entry,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            count,
                        )?;
                    }
                }
                // keep descending into the entry at the same level
                if !matches || !cursor.is_terminal(segments) {
                    let Some(entry) = map.reflect_get_mut(&*map_key) else {
                        continue;
                    };
                    descent_set(entry, segments, cursor, value_to_set, count)?;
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
                descent_set(&mut *owned, segments, cursor, value_to_set, count)?;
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
                    if cursor.is_terminal(segments) {
                        let result = apply_value(value_to_set, field);
                        if result.is_ok() {
                            *count += 1;
                        }
                        result?;
                    } else if cursor.is_group_end(segments) {
                        descent_set(field, segments, &cursor.next_group(), value_to_set, count)?;
                    } else {
                        linear_set(
                            field,
                            segments,
                            &cursor.next_in_group(),
                            value_to_set,
                            count,
                        )?;
                    }
                }
                descent_set(field, segments, cursor, value_to_set, count)?;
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
