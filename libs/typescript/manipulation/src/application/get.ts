// `get`: retrieve the value(s) at a JSONPath from a reflected source (port of
// libs/rust/manipulation/src/application/get.rs — go-json's `object.Get` /
// `recursiveGet` / `selectorGetLoop` / `recursiveDescentGet`). Returns every
// match as an array (go returns a slice for multi-match selectors and a single
// value otherwise — here unified as an array of values).

import type { PathSegment, PathSelector, RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { reflectRef } from "@dyn-rt/reflect";
import { PathCursor } from "../domain.ts";
import { ManipulationError } from "../error.ts";
import { children, isRootOnly, keyMatches, kindLabel, resolveIndex, selectorLabel, sliceIndices, structFieldBySelector, unionMemberIndices } from "./helpers.ts";

/**
 * Retrieves the value(s) in `source` at `segments`. An empty path or a lone
 * `$` yields the source itself. Returns one entry per match; an empty array
 * means the path simply matched nothing. Structural problems (unsupported
 * segment for the value's kind, out-of-range index/slice) throw
 * ManipulationError.
 */
export function get(source: unknown, segments: RecursiveDescentSegments): unknown[] {
  if (isRootOnly(segments)) {
    return [source];
  }
  const cursor = PathCursor.start(segments.groups.length);
  if (cursor.recursive === cursor.lastRecursive) {
    return linearGet(source, segments, cursor);
  }
  return descentGet(source, segments, cursor);
}

/** Advances past the current segment into `value`. */
function advanceGet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor): unknown[] {
  if (cursor.isTerminal(segments)) {
    return [value];
  }
  if (cursor.isGroupEnd(segments)) {
    return descentGet(value, segments, cursor.nextGroup());
  }
  return linearGet(value, segments, cursor.nextInGroup());
}

/** Linear traversal (no `..`): applies the current segment to `value`. */
function linearGet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor): unknown[] {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);
  const kind = reflectRef(value);

  switch (segment.selector.kind) {
    case "Root":
      return advanceGet(value, segments, cursor);
    case "Key": {
      const key = segment.selector.key;
      if (kind === "Map") {
        const map = value as Record<string, unknown>;
        return Object.prototype.hasOwnProperty.call(map, key) ? advanceGet(map[key], segments, cursor) : [];
      }
      if (kind === "Class") {
        const field = structFieldBySelector(value as object, segment.selector);
        return field !== undefined && Object.prototype.hasOwnProperty.call(value as object, key) ? advanceGet(field, segments, cursor) : [];
      }
      throw ManipulationError.pathSegmentInvalid(`key segment ${label} unsupported for kind ${kindLabel(kind)}`);
    }
    case "Index": {
      const index = segment.selector.index;
      if (kind === "Sequence") {
        const seq = value as unknown[];
        const idx = resolveIndex(index, seq.length);
        const element = seq[idx];
        return element === undefined ? [] : advanceGet(element, segments, cursor);
      }
      if (kind === "Class") {
        // tuples are struct-shaped with positional names: $[1] == field "1"
        const field = structFieldBySelector(value as object, segment.selector);
        return field !== undefined && Object.prototype.hasOwnProperty.call(value as object, String(index)) ? advanceGet(field, segments, cursor) : [];
      }
      throw ManipulationError.pathSegmentInvalid(`index segment ${label} unsupported for kind ${kindLabel(kind)}`);
    }
    case "Wildcard": {
      return selectorGet(children(value), segments, cursor);
    }
    case "Union": {
      return selectorGet(unionSelect(value, segment.selector.members), segments, cursor);
    }
    case "Slice": {
      if (kind !== "Sequence") {
        throw ManipulationError.pathSegmentInvalid(`slice segment ${label} unsupported for kind ${kindLabel(kind)}`);
      }
      const seq = value as unknown[];
      const selected = sliceIndices(segment.selector.slice, seq.length)
        .map((idx) => seq[idx])
        .filter((element) => element !== undefined);
      return selectorGet(selected, segments, cursor);
    }
    default:
      throw ManipulationError.pathSegmentInvalid(`unrecognized segment ${label}`);
  }
}

/** Applies a selector's selected values: terminal → all of them are results; otherwise each continues the traversal and results are flattened. */
function selectorGet(selected: unknown[], segments: RecursiveDescentSegments, cursor: PathCursor): unknown[] {
  if (cursor.isTerminal(segments)) {
    return selected;
  }
  const results: unknown[] = [];
  for (const value of selected) {
    // a child that cannot continue the path simply yields no results
    let child: unknown[];
    try {
      child = cursor.isGroupEnd(segments) ? descentGet(value, segments, cursor.nextGroup()) : linearGet(value, segments, cursor.nextInGroup());
    } catch {
      continue;
    }
    results.push(...child);
  }
  return results;
}

/** Selects union members: keys against maps/classes, indices against sequences. */
function unionSelect(value: unknown, members: PathSegment[]): unknown[] {
  const selected: unknown[] = [];
  const kind = reflectRef(value);
  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    for (const member of members) {
      if (member.selector.kind === "Key" && Object.prototype.hasOwnProperty.call(map, member.selector.key)) {
        selected.push(map[member.selector.key]);
      } else if (member.selector.kind === "Wildcard") {
        selected.push(...Object.values(map));
      }
    }
    return selected;
  }
  if (kind === "Sequence") {
    const seq = value as unknown[];
    for (const idx of unionMemberIndices(members, seq.length)) {
      const element = seq[idx];
      if (element !== undefined) selected.push(element);
    }
    return selected;
  }
  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    for (const member of members) {
      if (member.selector.kind === "Key" || member.selector.kind === "Index") {
        const field = structFieldBySelector(value as object, member.selector);
        if (field !== undefined) selected.push(field);
      } else if (member.selector.kind === "Wildcard") {
        selected.push(...Object.values(rec));
      }
    }
    return selected;
  }
  throw ManipulationError.pathSegmentInvalid(`union segment unsupported for kind ${kindLabel(kind)}`);
}

/** Recursive descent (`..`): searches the current group's key segment at the current level and all deeper levels. */
function descentGet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor): unknown[] {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);

  if (segment.selector.kind === "Root") {
    return linearGet(value, segments, cursor);
  }
  if (segment.selector.kind !== "Key") {
    throw ManipulationError.pathSegmentInvalid(`recursive descent search segment ${label} is not a key`);
  }
  const key = segment.selector.key;

  const results: unknown[] = [];
  const kind = reflectRef(value);
  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    for (const mapKey of Object.keys(map)) {
      const entry = map[mapKey];
      if (keyMatches(mapKey, key)) {
        try {
          results.push(...advanceGet(entry, segments, cursor));
        } catch {
          // a matched entry that cannot continue the path yields nothing
        }
      }
      // leaves (scalars) simply yield nothing at this level
      try {
        results.push(...descentGet(entry, segments, cursor));
      } catch {
        // deeper levels that cannot continue yield nothing
      }
    }
    return results;
  }
  if (kind === "Sequence") {
    for (const element of value as unknown[]) {
      try {
        results.push(...descentGet(element, segments, cursor));
      } catch {
        // skip
      }
    }
    return results;
  }
  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    for (const name of Object.keys(rec)) {
      const field = rec[name];
      if (name === key) {
        try {
          results.push(...advanceGet(field, segments, cursor));
        } catch {
          // skip
        }
      }
      try {
        results.push(...descentGet(field, segments, cursor));
      } catch {
        // skip
      }
    }
    return results;
  }
  // scalar/unknown leaf: nothing to search at this level
  return results;
}

export type { PathSelector };
