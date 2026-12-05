//! Address/walk use cases over node ids: find a field/group by its
//! `<depth>.<key>` id, linear recursive dive, and cursor moves (parent /
//! children / next / prev) relative to a position in the dive.
//!
//! Every entry point runs the model gate (`core::application::validate_model`)
//! first, so `group:depth` values are guaranteed correct and ids are
//! well-defined.

use dyn_rt_reflect::EntityMap;

use super::domain::NodeId;
use crate::core::application::{fields_of, is_group, props_of, read_order_of, validate_model};
use crate::core::domain::MetadataModel;
use crate::error::MetadatamodelError;

fn invalid_id(id: &str) -> MetadatamodelError {
    MetadatamodelError::Address {
        message: format!("invalid node id {id:?} (expected <depth>.<key>, e.g. 2.Bio)"),
    }
}

fn not_found(id: &str) -> MetadatamodelError {
    MetadatamodelError::Address {
        message: format!("no field/group with id {id:?}"),
    }
}

/// Locates `target` in the tree, returning the node's props map and its
/// parent's id (`None` for the root). Depth-first, read order.
fn locate<'a>(
    group: &'a MetadataModel,
    target: &NodeId,
    current: NodeId,
    parent: Option<NodeId>,
) -> Option<(&'a EntityMap, Option<NodeId>)> {
    if current == *target {
        return Some((group, parent));
    }
    if !is_group(group) {
        return None;
    }
    let fields = fields_of(group).ok()?;
    for key in read_order_of(group).ok()? {
        let entry = fields.get(&key)?;
        let props = props_of(entry).ok()?;
        let child = NodeId::new(&key, current.depth + 1);
        if let Some(found) = locate(props, target, child, Some(current.clone())) {
            return Some(found);
        }
    }
    None
}

/// Finds the field/group with node id `id` (e.g. `"2.Bio"`) — depth-first in
/// read order, first match wins.
pub fn find_by_id<'a>(
    model: &'a MetadataModel,
    id: &str,
) -> Result<&'a EntityMap, MetadatamodelError> {
    validate_model(model)?;
    let target = NodeId::parse(id).ok_or_else(|| invalid_id(id))?;
    locate(model, &target, NodeId::root(), None)
        .map(|(props, _)| props)
        .ok_or_else(|| not_found(id))
}

/// The linear recursive dive over the model: every node as `(id, props)` in
/// depth-first read order, root first (`0.$`). This is the cursor order for
/// up/down/next/prev navigation.
pub fn linear_dive(model: &MetadataModel) -> Result<Vec<(NodeId, &EntityMap)>, MetadatamodelError> {
    validate_model(model)?;
    let mut out = Vec::new();
    dive(model, NodeId::root(), &mut out)?;
    Ok(out)
}

fn dive<'a>(
    group: &'a MetadataModel,
    id: NodeId,
    out: &mut Vec<(NodeId, &'a EntityMap)>,
) -> Result<(), MetadatamodelError> {
    out.push((id.clone(), group));
    if !is_group(group) {
        return Ok(());
    }
    let fields = fields_of(group)?;
    for key in read_order_of(group)? {
        let entry = fields
            .get(&key)
            .ok_or_else(|| MetadatamodelError::Address {
                message: format!("field {key:?} missing from group:fields[0] during dive"),
            })?;
        let props = props_of(entry)?;
        dive(props, NodeId::new(&key, id.depth + 1), out)?;
    }
    Ok(())
}

/// The parent id of the node `id` (`None` when `id` is the root).
pub fn parent_of(model: &MetadataModel, id: &str) -> Result<Option<NodeId>, MetadatamodelError> {
    validate_model(model)?;
    let target = NodeId::parse(id).ok_or_else(|| invalid_id(id))?;
    locate(model, &target, NodeId::root(), None)
        .map(|(_, parent)| parent)
        .ok_or_else(|| not_found(id))
}

/// The direct children ids of the node `id`, in read order (empty for a leaf
/// field).
pub fn children_of(model: &MetadataModel, id: &str) -> Result<Vec<NodeId>, MetadatamodelError> {
    validate_model(model)?;
    let target = NodeId::parse(id).ok_or_else(|| invalid_id(id))?;
    let (props, _) = locate(model, &target, NodeId::root(), None).ok_or_else(|| not_found(id))?;
    if !is_group(props) {
        return Ok(Vec::new());
    }
    let fields = fields_of(props)?;
    let mut out = Vec::new();
    for key in read_order_of(props)? {
        if fields.get(&key).is_some() {
            out.push(NodeId::new(&key, target.depth + 1));
        }
    }
    Ok(out)
}

/// The id of the node after `id` in the linear dive (`None` at the end).
pub fn next_in_dive(model: &MetadataModel, id: &str) -> Result<Option<NodeId>, MetadatamodelError> {
    let entries = linear_dive(model)?;
    let target = NodeId::parse(id).ok_or_else(|| invalid_id(id))?;
    let position = entries
        .iter()
        .position(|(node_id, _)| *node_id == target)
        .ok_or_else(|| not_found(id))?;
    Ok(entries
        .get(position + 1)
        .map(|(node_id, _)| node_id.clone()))
}

/// The id of the node before `id` in the linear dive (`None` at the start).
pub fn prev_in_dive(model: &MetadataModel, id: &str) -> Result<Option<NodeId>, MetadatamodelError> {
    let entries = linear_dive(model)?;
    let target = NodeId::parse(id).ok_or_else(|| invalid_id(id))?;
    let position = entries
        .iter()
        .position(|(node_id, _)| *node_id == target)
        .ok_or_else(|| not_found(id))?;
    Ok(position
        .checked_sub(1)
        .and_then(|i| entries.get(i))
        .map(|(node_id, _)| node_id.clone()))
}
