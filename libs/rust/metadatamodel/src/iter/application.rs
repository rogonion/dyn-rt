//! Iter subdomain application use cases (port of go-metadatamodel/iter):
//! recursive walks over the metadata model's fields/groups —
//! [`for_each`] (visit), [`filter`] (remove fields/groups in place), and
//! [`map`] (replace field/group entries in place).
//!
//! All three walk each group's fields in read order (`group:read_order_of_fields`,
//! defaulting to the fields key order) and recurse into groups unless the
//! callback says otherwise. Callbacks receive the field/group's PROPS map
//! (the first element of its entry array), an [`EntityMap`].

use dyn_rt_reflect::{EntityMap, Reflect, ReflectRefMut};

use super::domain::{FilterDecision, Visit};
use crate::core::application::{
    fields_of, fields_of_mut, is_group, props_of, props_of_mut, read_order_of, validate_depths,
};
use crate::core::domain::{FIELDS_KEY, MetadataModel, props};
use crate::error::MetadatamodelError;

/// Recursively visits every field/group of `group` in read order (go's
/// `iter.ForEach`). The callback receives the field/group's props map.
pub fn for_each(
    group: &MetadataModel,
    callback: &mut dyn FnMut(&EntityMap) -> Visit,
) -> Result<(), MetadatamodelError> {
    validate_depths(group)?;
    for_each_at(group, callback)
}

/// Recursive worker (no re-validation: nested groups carry depth >= 1).
fn for_each_at(
    group: &MetadataModel,
    callback: &mut dyn FnMut(&EntityMap) -> Visit,
) -> Result<(), MetadatamodelError> {
    let order = read_order_of(group)?;
    let fields = fields_of(group)?;

    for key in &order {
        let entry = fields
            .get(key)
            .ok_or_else(|| MetadatamodelError::InvalidModel {
                message: format!("field {key:?} not found in {FIELDS_KEY}[0]"),
            })?;
        let props = props_of(entry)?;
        let visit = callback(props);
        if visit.terminate {
            return Ok(());
        }
        if is_group(props) && !visit.skip_fields {
            for_each_at(props, callback)?;
        }
    }
    Ok(())
}

/// Recursively removes fields/groups from `group` in place (go's
/// `iter.Filter`): the callback decides per field/group; a removed entry is
/// deleted from the `group:fields[0]` map and from
/// `group:read_order_of_fields` when that prop is present.
pub fn filter(
    group: &mut MetadataModel,
    callback: &mut dyn FnMut(&EntityMap) -> FilterDecision,
) -> Result<(), MetadatamodelError> {
    validate_depths(group)?;
    filter_at(group, callback)
}

/// Recursive worker (no re-validation: nested groups carry depth >= 1).
fn filter_at(
    group: &mut MetadataModel,
    callback: &mut dyn FnMut(&EntityMap) -> FilterDecision,
) -> Result<(), MetadatamodelError> {
    let order = read_order_of(group)?;

    for key in &order {
        // decide from the current props
        let decision = {
            let fields = fields_of(group)?;
            let entry = fields
                .get(key)
                .ok_or_else(|| MetadatamodelError::InvalidModel {
                    message: format!("field {key:?} not found in {FIELDS_KEY}[0]"),
                })?;
            callback(props_of(entry)?)
        };

        if !decision.retain {
            remove_field(group, key);
            continue;
        }

        if decision.skip_fields {
            continue;
        }

        // recurse into the group's fields (through the mutable entry)
        let fields = fields_of_mut(group)?;
        let Some(entry) = fields.get_mut(key) else {
            continue;
        };
        let props = props_of_mut(entry)?;
        if is_group(props) {
            filter_at(props, callback)?;
        }
    }
    Ok(())
}

/// Removes field/group `key` from the group's fields map and from its
/// `group:read_order_of_fields` array when present.
fn remove_field(group: &mut MetadataModel, key: &str) {
    if let Ok(fields) = fields_of_mut(group) {
        fields.remove(key);
    }
    if let Some(order) = group.get_mut(props::GROUP_READ_ORDER_OF_FIELDS)
        && let ReflectRefMut::Sequence(sequence) = order.reflect_ref_mut()
    {
        let stale: Vec<usize> = sequence
            .reflect_iter()
            .enumerate()
            .filter(|(_, entry)| entry.reflect_scalar_string().as_deref() == Some(key))
            .map(|(index, _)| index)
            .collect();
        for index in stale.into_iter().rev() {
            let _ = sequence.reflect_delete_index(index);
        }
    }
}

/// The `map` callback: receives the current props map, returns the new ENTRY
/// (the array value stored under the field name in `group:fields[0]`) plus
/// whether to skip the nested fields.
pub type MapCallback<'a> = dyn FnMut(&EntityMap) -> (Box<dyn Reflect>, bool) + 'a;

/// Recursively replaces field/group entries in place (go's `iter.Map`): the
/// callback receives the current props map and returns the new ENTRY
/// (the array value stored under the field name in `group:fields[0]`) plus
/// whether to skip the nested fields.
pub fn map(
    group: &mut MetadataModel,
    callback: &mut MapCallback<'_>,
) -> Result<(), MetadatamodelError> {
    validate_depths(group)?;
    map_at(group, callback)
}

/// Recursive worker (no re-validation: nested groups carry depth >= 1).
fn map_at(
    group: &mut MetadataModel,
    callback: &mut MapCallback<'_>,
) -> Result<(), MetadatamodelError> {
    let order = read_order_of(group)?;

    for key in &order {
        // compute the replacement from the current props
        let (new_entry, skip_fields) = {
            let fields = fields_of(group)?;
            let entry = fields
                .get(key)
                .ok_or_else(|| MetadatamodelError::InvalidModel {
                    message: format!("field {key:?} not found in {FIELDS_KEY}[0]"),
                })?;
            callback(props_of(entry)?)
        };

        // write the new entry back, then recurse into it if it is a group
        let fields = fields_of_mut(group)?;
        if !fields.contains_key(key) {
            continue;
        }
        fields.insert(key, new_entry);
        if !skip_fields && let Some(entry) = fields.get_mut(key) {
            let props = props_of_mut(entry)?;
            if is_group(props) {
                map_at(props, callback)?;
            }
        }
    }
    Ok(())
}
