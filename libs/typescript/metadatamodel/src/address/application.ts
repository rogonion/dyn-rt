// Address/walk use cases over node ids (port of
// libs/rust/metadatamodel/src/address/application.rs): find a field/group by
// its `<depth>.<key>` id, linear recursive dive, and cursor moves (parent /
// children / next / prev) relative to a position in the dive.
//
// Every entry point runs the model gate (`core` `validateModel`) first, so
// `group:depth` values are guaranteed correct and ids are well-defined.

import { MetadatamodelError } from "../error.ts";
import { fieldsOf, isGroup, propsOf, readOrderOf, validateModel } from "../core/application.ts";
import type { EntityMap, MetadataModel } from "../core/domain.ts";
import { NodeId } from "./domain.ts";

function invalidId(id: string): MetadatamodelError {
  return MetadatamodelError.address(`invalid node id ${JSON.stringify(id)} (expected <depth>.<key>, e.g. 2.Bio)`);
}

function notFound(id: string): MetadatamodelError {
  return MetadatamodelError.address(`no field/group with id ${JSON.stringify(id)}`);
}

/**
 * Locates `target` in the tree, returning the node's props map and its
 * parent's id (`undefined` for the root). Depth-first, read order.
 */
function locate(group: MetadataModel, target: NodeId, current: NodeId, parent: NodeId | undefined): [EntityMap, NodeId | undefined] | undefined {
  if (current.equals(target)) {
    return [group, parent];
  }
  if (!isGroup(group)) {
    return undefined;
  }
  let fields: EntityMap;
  try {
    fields = fieldsOf(group);
  } catch {
    return undefined;
  }
  let order: string[];
  try {
    order = readOrderOf(group);
  } catch {
    return undefined;
  }
  for (const key of order) {
    const entry = fields[key];
    if (entry === undefined) return undefined;
    let fieldProps: EntityMap;
    try {
      fieldProps = propsOf(entry);
    } catch {
      return undefined;
    }
    const child = NodeId.new(key, current.depth + 1);
    const found = locate(fieldProps, target, child, current);
    if (found !== undefined) {
      return found;
    }
  }
  return undefined;
}

/**
 * Finds the field/group with node id `id` (e.g. `"2.Bio"`) — depth-first in
 * read order, first match wins.
 */
export function findById(model: MetadataModel, id: string): EntityMap {
  validateModel(model);
  const target = NodeId.parse(id);
  if (target === undefined) throw invalidId(id);
  const found = locate(model, target, NodeId.root(), undefined);
  if (found === undefined) throw notFound(id);
  return found[0];
}

/**
 * The linear recursive dive over the model: every node as `[id, props]` in
 * depth-first read order, root first (`0.$`). This is the cursor order for
 * up/down/next/prev navigation.
 */
export function linearDive(model: MetadataModel): Array<[NodeId, EntityMap]> {
  validateModel(model);
  const out: Array<[NodeId, EntityMap]> = [];
  dive(model, NodeId.root(), out);
  return out;
}

function dive(group: MetadataModel, id: NodeId, out: Array<[NodeId, EntityMap]>): void {
  out.push([id, group]);
  if (!isGroup(group)) {
    return;
  }
  const fields = fieldsOf(group);
  for (const key of readOrderOf(group)) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.address(`field ${JSON.stringify(key)} missing from group:fields[0] during dive`);
    }
    dive(propsOf(entry), NodeId.new(key, id.depth + 1), out);
  }
}

/** The parent id of the node `id` (`undefined` when `id` is the root). */
export function parentOf(model: MetadataModel, id: string): NodeId | undefined {
  validateModel(model);
  const target = NodeId.parse(id);
  if (target === undefined) throw invalidId(id);
  const found = locate(model, target, NodeId.root(), undefined);
  if (found === undefined) throw notFound(id);
  return found[1];
}

/**
 * The direct children ids of the node `id`, in read order (empty for a leaf
 * field).
 */
export function childrenOf(model: MetadataModel, id: string): NodeId[] {
  validateModel(model);
  const target = NodeId.parse(id);
  if (target === undefined) throw invalidId(id);
  const found = locate(model, target, NodeId.root(), undefined);
  if (found === undefined) throw notFound(id);
  const props = found[0];
  if (!isGroup(props)) {
    return [];
  }
  const fields = fieldsOf(props);
  const out: NodeId[] = [];
  for (const key of readOrderOf(props)) {
    if (Object.prototype.hasOwnProperty.call(fields, key)) {
      out.push(NodeId.new(key, target.depth + 1));
    }
  }
  return out;
}

/** The id of the node after `id` in the linear dive (`undefined` at the end). */
export function nextInDive(model: MetadataModel, id: string): NodeId | undefined {
  const entries = linearDive(model);
  const target = NodeId.parse(id);
  if (target === undefined) throw invalidId(id);
  const position = entries.findIndex(([nodeId]) => nodeId.equals(target));
  if (position < 0) throw notFound(id);
  return entries[position + 1]?.[0];
}

/** The id of the node before `id` in the linear dive (`undefined` at the start). */
export function prevInDive(model: MetadataModel, id: string): NodeId | undefined {
  const entries = linearDive(model);
  const target = NodeId.parse(id);
  if (target === undefined) throw invalidId(id);
  const position = entries.findIndex(([nodeId]) => nodeId.equals(target));
  if (position < 0) throw notFound(id);
  return position > 0 ? entries[position - 1]![0] : undefined;
}
