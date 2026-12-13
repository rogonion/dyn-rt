// `delete`: remove the value(s) at a JSONPath from a reflected source (port of
// libs/rust/manipulation/src/application/delete.rs — go-json's
// `object.Delete` / `recursiveDelete` / `recursiveDescentDelete`). Deletion is
// parent-side: a map key is removed, a sequence element is spliced out
// (descending, so indices stay valid), a class field is reset to its zero
// value. Returns the number of values deleted.

import type { RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { reflectClone, reflectRef, reflectZero } from "@dyn-rt/reflect";
import { PathCursor } from "../domain.ts";
import { ManipulationError } from "../error.ts";
import { isRootOnly, keyMatches, kindLabel, resolveIndex, selectorLabel, sliceIndices, structFieldBySelector, unionMemberIndices } from "./helpers.ts";

type CountFn = () => void;

/** Deletes the value(s) in `source` at `segments`, returning how many were deleted. A lone `$`/empty path resets the source to its zero value. */
export function deleteAt(source: unknown, segments: RecursiveDescentSegments): number {
  if (isRootOnly(segments)) {
    const zero = reflectZero(source);
    if (typeof source === "object" && source !== null) {
      // reset root in place
      const rec = source as Record<string, unknown>;
      for (const key of Object.keys(rec)) delete rec[key];
      if (Array.isArray(source)) (source as unknown[]).length = 0;
      if (zero !== undefined && typeof zero === "object" && zero !== null) {
        Object.assign(rec, zero);
      }
    }
    return 1;
  }
  let count = 0;
  const bump: CountFn = () => {
    count += 1;
  };
  const cursor = PathCursor.start(segments.groups.length);
  if (cursor.recursive === cursor.lastRecursive) {
    linearDelete(source, segments, cursor, bump);
  } else {
    descentDelete(source, segments, cursor, bump);
  }
  return count;
}

/** Linear traversal (no `..`); deletes at the current segment. */
function linearDelete(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, bump: CountFn): void {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);
  const terminal = cursor.isTerminal(segments);
  const kind = reflectRef(value);

  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    if (segment.selector.kind === "Root") return advanceDelete(value, segments, cursor, bump);
    if (segment.selector.kind === "Key") {
      const key = segment.selector.key;
      if (!Object.prototype.hasOwnProperty.call(map, key)) return; // deleting a non-existent key: no-op
      if (terminal) {
        delete map[key];
        bump();
      } else {
        linearDelete(map[key], segments, cursor.nextInGroup(), bump);
      }
      return;
    }
    if (segment.selector.kind === "Wildcard") {
      for (const key of Object.keys(map)) {
        if (terminal) {
          delete map[key];
          bump();
        } else {
          linearDelete(map[key], segments, cursor.nextInGroup(), bump);
        }
      }
      return;
    }
    if (segment.selector.kind === "Union") {
      for (const member of segment.selector.members) {
        if (member.selector.kind === "Key") {
          const key = member.selector.key;
          if (!Object.prototype.hasOwnProperty.call(map, key)) continue;
          if (terminal) {
            delete map[key];
            bump();
          } else {
            linearDelete(map[key], segments, cursor.nextInGroup(), bump);
          }
        }
      }
      return;
    }
    throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind map`);
  }

  if (kind === "Sequence") {
    const seq = value as unknown[];
    if (segment.selector.kind === "Root") return advanceDelete(value, segments, cursor, bump);
    if (segment.selector.kind === "Index") {
      const idx = resolveIndex(segment.selector.index, seq.length);
      if (terminal) {
        seq.splice(idx, 1);
        bump();
      } else {
        const owned = reflectClone(seq[idx]);
        linearDelete(owned, segments, cursor.nextInGroup(), bump);
        seq[idx] = owned;
      }
      return;
    }
    let indices: number[];
    if (segment.selector.kind === "Wildcard") {
      indices = Array.from({ length: seq.length }, (_, i) => i);
    } else if (segment.selector.kind === "Union") {
      indices = unionMemberIndices(segment.selector.members, seq.length);
    } else if (segment.selector.kind === "Slice") {
      indices = sliceIndices(segment.selector.slice, seq.length);
    } else {
      throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind sequence`);
    }
    // delete highest index first so earlier indices stay valid
    indices.sort((a, b) => b - a);
    const deduped = [...new Set(indices)];
    for (const idx of deduped) {
      if (terminal) {
        seq.splice(idx, 1);
        bump();
      } else {
        const owned = reflectClone(seq[idx]);
        linearDelete(owned, segments, cursor.nextInGroup(), bump);
        seq[idx] = owned;
      }
    }
    return;
  }

  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    if (segment.selector.kind === "Root") return advanceDelete(value, segments, cursor, bump);
    if (segment.selector.kind === "Key" || segment.selector.kind === "Index") {
      const name = segment.selector.kind === "Key" ? segment.selector.key : String(segment.selector.index);
      if (!Object.prototype.hasOwnProperty.call(rec, name)) return;
      if (terminal) {
        rec[name] = reflectZero(rec[name]); // struct field resets to zero
        bump();
      } else {
        linearDelete(rec[name], segments, cursor.nextInGroup(), bump);
      }
      return;
    }
    if (segment.selector.kind === "Wildcard") {
      for (const name of Object.keys(rec)) {
        if (terminal) {
          rec[name] = reflectZero(rec[name]);
          bump();
        } else {
          linearDelete(rec[name], segments, cursor.nextInGroup(), bump);
        }
      }
      return;
    }
    if (segment.selector.kind === "Union") {
      for (const member of segment.selector.members) {
        if (member.selector.kind === "Key" || member.selector.kind === "Index") {
          const name = member.selector.kind === "Key" ? member.selector.key : String(member.selector.index);
          if (!Object.prototype.hasOwnProperty.call(rec, name)) continue;
          if (terminal) {
            rec[name] = reflectZero(rec[name]);
            bump();
          } else {
            linearDelete(rec[name], segments, cursor.nextInGroup(), bump);
          }
        }
      }
      return;
    }
    throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind struct`);
  }

  throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind ${kindLabel(kind)}`);
}

/** Advances past the current segment (used for the root segment). */
function advanceDelete(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, bump: CountFn): void {
  if (cursor.isTerminal(segments)) {
    const rec = value as Record<string, unknown>;
    if (typeof value === "object" && value !== null) {
      if (Array.isArray(value)) (value as unknown[]).length = 0;
      else for (const key of Object.keys(rec)) rec[key] = reflectZero(rec[key]);
      bump();
      return;
    }
    throw ManipulationError.valueAtPathSegmentInvalid("cannot reset a scalar to zero in place");
  }
  if (cursor.isGroupEnd(segments)) {
    descentDelete(value, segments, cursor.nextGroup(), bump);
    return;
  }
  linearDelete(value, segments, cursor.nextInGroup(), bump);
}

/** Recursive descent (`..`) delete. */
function descentDelete(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, bump: CountFn): void {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);

  if (segment.selector.kind === "Root") return linearDelete(value, segments, cursor, bump);
  if (segment.selector.kind !== "Key") {
    throw ManipulationError.pathSegmentInvalid(`recursive descent search segment ${label} is not a key`);
  }
  const key = segment.selector.key;
  const kind = reflectRef(value);

  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    for (const mapKey of Object.keys(map)) {
      const matches = keyMatches(mapKey, key);
      if (matches && cursor.isTerminal(segments)) {
        delete map[mapKey];
        bump();
        continue;
      }
      if (matches) {
        if (cursor.isGroupEnd(segments)) descentDelete(map[mapKey], segments, cursor.nextGroup(), bump);
        else linearDelete(map[mapKey], segments, cursor.nextInGroup(), bump);
      }
      // keep descending into the entry at the same level
      descentDelete(map[mapKey], segments, cursor, bump);
    }
    return;
  }
  if (kind === "Sequence") {
    const seq = value as unknown[];
    for (let idx = seq.length - 1; idx >= 0; idx--) {
      const owned = reflectClone(seq[idx]);
      descentDelete(owned, segments, cursor, bump);
      seq[idx] = owned;
    }
    return;
  }
  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    for (const name of Object.keys(rec)) {
      if (name === key && cursor.isTerminal(segments)) {
        rec[name] = reflectZero(rec[name]);
        bump();
        continue;
      }
      if (name === key) {
        if (cursor.isGroupEnd(segments)) descentDelete(rec[name], segments, cursor.nextGroup(), bump);
        else linearDelete(rec[name], segments, cursor.nextInGroup(), bump);
      }
      descentDelete(rec[name], segments, cursor, bump);
    }
    return;
  }
  throw ManipulationError.valueAtPathSegmentInvalid(`unsupported value at recursive descent search segment ${label} (kind ${kindLabel(kind)})`);
}

export { structFieldBySelector };
