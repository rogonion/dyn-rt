// Iter subdomain application use cases (port of
// libs/rust/metadatamodel/src/iter/application.rs — go-metadatamodel/iter):
// recursive walks over the metadata model's fields/groups —
// `forEach` (visit), `filter` (remove fields/groups in place), and
// `map` (replace field/group entries in place).
//
// All three walk each group's fields in read order (`group:read_order_of_fields`,
// defaulting to the fields key order) and recurse into groups unless the
// callback says otherwise. Callbacks receive the field/group's PROPS map
// (the first element of its entry array), an `EntityMap`.
//
// Rust `Result<T, MetadatamodelError>` becomes "return T or throw
// MetadatamodelError". TS adaptation: plain objects/arrays are always live
// references, so the Rust `_mut` accessors collapse into the plain ones.

import { asSequence, scalarString } from "@dyn-rt/reflect";
import { FIELDS_KEY, fieldsOf, fieldsOfMut, isGroup, props, propsOf, propsOfMut, readOrderOf, validateModel } from "../core/index.ts";
import type { EntityMap, MetadataModel } from "../core/index.ts";
import { MetadatamodelError } from "../error.ts";
import { FilterDecision, Visit } from "./domain.ts";

/**
 * Recursively visits every field/group of `group` in read order (go's
 * `iter.ForEach`). The callback receives the field/group's props map.
 */
export function forEach(group: MetadataModel, callback: (props: EntityMap) => Visit): void {
  validateModel(group);
  forEachAt(group, callback);
}

/** Recursive worker (no re-validation: nested groups carry depth >= 1). */
function forEachAt(group: MetadataModel, callback: (props: EntityMap) => Visit): void {
  const order = readOrderOf(group);
  const fields = fieldsOf(group);

  for (const key of order) {
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${FIELDS_KEY}[0]`);
    }
    const props = propsOf(entry);
    const visit = callback(props);
    if (visit.terminate) {
      return;
    }
    if (isGroup(props) && !visit.skipFields) {
      forEachAt(props, callback);
    }
  }
}

/**
 * Recursively removes fields/groups from `group` in place (go's
 * `iter.Filter`): the callback decides per field/group; a removed entry is
 * deleted from the `group:fields[0]` map and from
 * `group:read_order_of_fields` when that prop is present.
 */
export function filter(group: MetadataModel, callback: (props: EntityMap) => FilterDecision): void {
  validateModel(group);
  filterAt(group, callback);
}

/** Recursive worker (no re-validation: nested groups carry depth >= 1). */
function filterAt(group: MetadataModel, callback: (props: EntityMap) => FilterDecision): void {
  const order = readOrderOf(group);

  for (const key of order) {
    // decide from the current props
    const fields = fieldsOf(group);
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${FIELDS_KEY}[0]`);
    }
    const decision = callback(propsOf(entry));

    if (!decision.retain) {
      removeField(group, key);
      continue;
    }

    if (decision.skipFields) {
      continue;
    }

    // recurse into the group's fields (through the live mutable reference)
    const mutableFields = fieldsOfMut(group);
    const mutableEntry = mutableFields[key];
    if (mutableEntry === undefined) {
      continue;
    }
    const props = propsOfMut(mutableEntry);
    if (isGroup(props)) {
      filterAt(props, callback);
    }
  }
}

/**
 * Removes field/group `key` from the group's fields map and from its
 * `group:read_order_of_fields` array when present.
 */
function removeField(group: MetadataModel, key: string): void {
  try {
    delete fieldsOfMut(group)[key];
  } catch {
    // Rust: `if let Ok(fields) = fields_of_mut(group)` — a missing fields
    // array just skips the store removal
  }
  const orderValue = group[props.GROUP_READ_ORDER_OF_FIELDS];
  const order = asSequence(orderValue);
  if (order !== undefined) {
    const stale: number[] = [];
    for (let index = 0; index < order.length; index++) {
      if (scalarString(order[index]) === key) {
        stale.push(index);
      }
    }
    for (const index of stale.reverse()) {
      order.splice(index, 1);
    }
  }
}

/**
 * The `map` callback: receives the current props map, returns the new ENTRY
 * (the array value stored under the field name in `group:fields[0]`) plus
 * whether to skip the nested fields.
 *
 * TS adaptation: Rust's `Box<dyn Reflect>` becomes `unknown`.
 */
export type MapCallback = (props: EntityMap) => [newEntry: unknown, skipFields: boolean];

/**
 * Recursively replaces field/group entries in place (go's `iter.Map`): the
 * callback receives the current props map and returns the new ENTRY
 * (the array value stored under the field name in `group:fields[0]`) plus
 * whether to skip the nested fields.
 */
export function map(group: MetadataModel, callback: MapCallback): void {
  validateModel(group);
  mapAt(group, callback);
}

/** Recursive worker (no re-validation: nested groups carry depth >= 1). */
function mapAt(group: MetadataModel, callback: MapCallback): void {
  const order = readOrderOf(group);

  for (const key of order) {
    // compute the replacement from the current props
    const fields = fieldsOf(group);
    const entry = fields[key];
    if (entry === undefined) {
      throw MetadatamodelError.invalidModel(`field ${JSON.stringify(key)} not found in ${FIELDS_KEY}[0]`);
    }
    const [newEntry, skipFields] = callback(propsOf(entry));

    // write the new entry back, then recurse into it if it is a group
    const mutableFields = fieldsOfMut(group);
    if (!Object.prototype.hasOwnProperty.call(mutableFields, key)) {
      continue;
    }
    mutableFields[key] = newEntry;
    if (!skipFields) {
      const updated = mutableFields[key];
      if (updated !== undefined) {
        const props = propsOfMut(updated);
        if (isGroup(props)) {
          mapAt(props, callback);
        }
      }
    }
  }
}
