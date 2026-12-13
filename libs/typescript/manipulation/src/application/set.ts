// `set`: create or update the value(s) at a JSONPath in a reflected source
// (port of libs/rust/manipulation/src/application/set.rs — go-json's
// `object.Set` / `recursiveSet` / `recursiveDescentSet`).
//
// Manipulation does NO conversion: the value is applied onto the destination
// as-is via reflectApply, and a shape mismatch is a ReflectApply error.
// Missing intermediate structures (map entries, sequence elements) are created
// from zero values. Returns the number of values set.

import type { PathSelector, RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { reflectClone, reflectRef, reflectTypeName, ReflectError, reflectApply } from "@dyn-rt/reflect";
import { PathCursor } from "../domain.ts";
import { ManipulationError } from "../error.ts";
import { defaultSequenceElement, isRootOnly, keyMatches, kindLabel, resolveSetIndex, selectorLabel, sliceIndices, structFieldBySelector, unionMemberIndices } from "./helpers.ts";

/** A mutable slot (map entry, sequence index, class field). */
interface Slot {
  get(): unknown;
  set(v: unknown): void;
}

/** Applies `value` onto the slot's target as-is (no conversion): object targets are applied in place via reflectApply (identity kept), scalar slots are replaced; a shape mismatch is a ReflectApply error carrying the reflect source. */
function applyToSlot(slot: Slot, value: unknown): void {
  const target = slot.get();
  const targetIsObject = typeof target === "object" && target !== null;
  const valueIsObject = typeof value === "object" && value !== null;
  if (targetIsObject && valueIsObject) {
    try {
      reflectApply(target, value);
    } catch (err) {
      throw ManipulationError.reflectApply(err as ReflectError);
    }
    return;
  }
  const targetKind = reflectRef(target);
  const valueKind = reflectRef(value);
  if (targetKind !== valueKind || (targetKind === "Scalar" && typeof target !== typeof value)) {
    // no conversion: scalar concrete types must match exactly (number vs
    // string vs boolean vs bigint are different shapes)
    throw ManipulationError.reflectApply(ReflectError.shapeMismatch("reflectApply", reflectTypeName(target), reflectTypeName(value)));
  }
  slot.set(reflectClone(value));
}

/** Sets `value` at `segments` in `source`, applying it as-is (no conversion). A lone `$`/empty path applies onto the source itself. Returns how many values were set. */
export function set(source: unknown, segments: RecursiveDescentSegments, value: unknown): number {
  if (isRootOnly(segments)) {
    applyToSlot(
      {
        get: () => source,
        set: () => {
          throw ManipulationError.valueAtPathSegmentInvalid("cannot replace a borrowed root scalar");
        },
      },
      value,
    );
    return 1;
  }
  let count = 0;
  const cursor = PathCursor.start(segments.groups.length);
  if (cursor.recursive === cursor.lastRecursive) {
    linearSet(source, segments, cursor, value, () => {
      count += 1;
    });
  } else {
    descentSet(source, segments, cursor, value, () => {
      count += 1;
    });
  }
  return count;
}

type CountFn = () => void;

/** When a non-terminal path continues into a missing/scalar map entry, create the intermediate container go would create: `[]` when the next segment targets a sequence, `{}` otherwise. */
function ensureChildContainer(slot: Slot, segments: RecursiveDescentSegments, cursor: PathCursor): void {
  const child = slot.get();
  if (child !== null && child !== undefined && reflectRef(child) !== "Scalar") return;
  let nextKind: string | undefined;
  if (!cursor.isGroupEnd(segments)) {
    nextKind = segments.groups[cursor.recursive]!.segments[cursor.collection + 1]?.selector.kind;
  } else {
    nextKind = segments.groups[cursor.recursive + 1]?.segments[0]?.selector.kind;
  }
  slot.set(nextKind === "Index" || nextKind === "Slice" ? [] : {});
}

function mapSlot(map: Record<string, unknown>, key: string): Slot {
  return {
    get: () => map[key],
    set: (v) => {
      map[key] = v;
    },
  };
}

function seqSlot(seq: unknown[], idx: number): Slot {
  return {
    get: () => seq[idx],
    set: (v) => {
      seq[idx] = v;
    },
  };
}

function classSlot(obj: object, name: string): Slot {
  const rec = obj as Record<string, unknown>;
  return {
    get: () => rec[name],
    set: (v) => {
      rec[name] = v;
    },
  };
}

/** Ensures a map entry exists, creating it with a `null` default when absent (TS has no static value-type info; the Rust side uses the value type's constructor/zero). Returns true when the entry was created. */
function ensureMapEntry(map: Record<string, unknown>, key: string): boolean {
  if (Object.prototype.hasOwnProperty.call(map, key)) return false;
  map[key] = null;
  return true;
}

/** Linear traversal (no `..`); sets at the current segment. */
function linearSet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, valueToSet: unknown, bump: CountFn): void {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);
  const terminal = cursor.isTerminal(segments);
  const kind = reflectRef(value);

  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    if (segment.selector.kind === "Root") return advanceSet(value, segments, cursor, valueToSet, bump);
    if (segment.selector.kind === "Key") {
      const key = segment.selector.key;
      const created = ensureMapEntry(map, key);
      const slot = mapSlot(map, key);
      if (terminal) {
        if (created) slot.set(reflectClone(valueToSet));
        else applyToSlot(slot, valueToSet);
        bump();
      } else {
        ensureChildContainer(slot, segments, cursor);
        linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
      }
      return;
    }
    if (segment.selector.kind === "Wildcard") {
      for (const key of Object.keys(map)) {
        ensureMapEntry(map, key);
        const slot = mapSlot(map, key);
        if (terminal) {
          applyToSlot(slot, valueToSet);
          bump();
        } else {
          ensureChildContainer(slot, segments, cursor);
          linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
        }
      }
      return;
    }
    if (segment.selector.kind === "Union") {
      for (const member of segment.selector.members) {
        if (member.selector.kind === "Key") {
          const key = member.selector.key;
          const created = ensureMapEntry(map, key);
          const slot = mapSlot(map, key);
          if (terminal) {
            if (created) slot.set(reflectClone(valueToSet));
            else applyToSlot(slot, valueToSet);
            bump();
          } else {
            ensureChildContainer(slot, segments, cursor);
            linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
          }
        }
      }
      return;
    }
    throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind map`);
  }

  if (kind === "Sequence") {
    const seq = value as unknown[];
    if (segment.selector.kind === "Root") return advanceSet(value, segments, cursor, valueToSet, bump);
    if (segment.selector.kind === "Index") {
      // unlike get, a set index may be past the end (expansion)
      const idx = resolveSetIndex(segment.selector.index, seq.length);
      setSequenceIndex(seq, idx, segments, cursor, terminal, valueToSet, bump);
      return;
    }
    let indices: number[] = [];
    if (segment.selector.kind === "Wildcard") {
      indices = Array.from({ length: seq.length }, (_, i) => i);
    } else if (segment.selector.kind === "Union") {
      indices = unionMemberIndices(segment.selector.members, seq.length);
    } else if (segment.selector.kind === "Slice") {
      indices = sliceIndices(segment.selector.slice, seq.length);
    } else {
      throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind sequence`);
    }
    for (const idx of indices) setSequenceIndex(seq, idx, segments, cursor, terminal, valueToSet, bump);
    return;
  }

  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    if (segment.selector.kind === "Root") return advanceSet(value, segments, cursor, valueToSet, bump);
    if (segment.selector.kind === "Key" || segment.selector.kind === "Index") {
      const name = segment.selector.kind === "Key" ? segment.selector.key : String(segment.selector.index);
      if (!Object.prototype.hasOwnProperty.call(rec, name)) {
        throw ManipulationError.valueAtPathSegmentInvalid(`struct field ${label} not found`);
      }
      const slot = classSlot(value as object, name);
      if (terminal) {
        applyToSlot(slot, valueToSet);
        bump();
      } else {
        ensureChildContainer(slot, segments, cursor);
        linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
      }
      return;
    }
    if (segment.selector.kind === "Wildcard") {
      for (const name of Object.keys(rec)) {
        const slot = classSlot(value as object, name);
        if (terminal) {
          applyToSlot(slot, valueToSet);
          bump();
        } else {
          ensureChildContainer(slot, segments, cursor);
          linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
        }
      }
      return;
    }
    if (segment.selector.kind === "Union") {
      for (const member of segment.selector.members) {
        if (member.selector.kind === "Key" || member.selector.kind === "Index") {
          const name = member.selector.kind === "Key" ? member.selector.key : String(member.selector.index);
          if (!Object.prototype.hasOwnProperty.call(rec, name)) continue;
          const slot = classSlot(value as object, name);
          if (terminal) {
            applyToSlot(slot, valueToSet);
            bump();
          } else {
            linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
          }
        }
      }
      return;
    }
    throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind struct`);
  }

  throw ManipulationError.pathSegmentInvalid(`segment ${label} unsupported for kind ${kindLabel(kind)}`);
}

/** Sets one sequence index: replaces in place, appends at the end, or expands with defaults up to the index (go's "set slice index with expansion"). */
function setSequenceIndex(seq: unknown[], idx: number, segments: RecursiveDescentSegments, cursor: PathCursor, terminal: boolean, valueToSet: unknown, bump: CountFn): void {
  // expand with defaults when the index is past the end
  while (seq.length <= idx) {
    seq.push(defaultSequenceElement(seq));
  }
  const slot = seqSlot(seq, idx);
  if (terminal) {
    applyToSlot(slot, valueToSet);
    bump();
    return;
  }
  // recurse into a clone of the element, then write it back
  const owned = reflectClone(slot.get());
  linearSet(owned, segments, cursor.nextInGroup(), valueToSet, bump);
  seq[idx] = owned;
}

/** Advances past the current (root) segment. */
function advanceSet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, valueToSet: unknown, bump: CountFn): void {
  if (cursor.isTerminal(segments)) {
    applyToSlot(
      {
        get: () => value,
        set: () => {
          throw ManipulationError.valueAtPathSegmentInvalid("cannot replace a borrowed root scalar");
        },
      },
      valueToSet,
    );
    bump();
    return;
  }
  if (cursor.isGroupEnd(segments)) {
    descentSet(value, segments, cursor.nextGroup(), valueToSet, bump);
    return;
  }
  linearSet(value, segments, cursor.nextInGroup(), valueToSet, bump);
}

/** Recursive descent (`..`) set: applies the rest of the path at every level where the search key matches, and keeps descending into all children. */
function descentSet(value: unknown, segments: RecursiveDescentSegments, cursor: PathCursor, valueToSet: unknown, bump: CountFn): void {
  const segment = segments.groups[cursor.recursive]!.segments[cursor.collection]!;
  const label = selectorLabel(segment.selector);

  if (segment.selector.kind === "Root") return linearSet(value, segments, cursor, valueToSet, bump);
  if (segment.selector.kind !== "Key") {
    throw ManipulationError.pathSegmentInvalid(`recursive descent search segment ${label} is not a key`);
  }
  const key = segment.selector.key;
  const kind = reflectRef(value);

  if (kind === "Map") {
    const map = value as Record<string, unknown>;
    for (const mapKey of Object.keys(map)) {
      const matches = keyMatches(mapKey, key);
      const slot = mapSlot(map, mapKey);
      if (matches) {
        if (cursor.isTerminal(segments)) {
          applyToSlot(slot, valueToSet);
          bump();
        } else if (cursor.isGroupEnd(segments)) {
          descentSet(slot.get(), segments, cursor.nextGroup(), valueToSet, bump);
        } else {
          linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
        }
      }
      // keep descending into the entry at the same level
      if (!matches || !cursor.isTerminal(segments)) {
        descentSet(slot.get(), segments, cursor, valueToSet, bump);
      }
    }
    return;
  }
  if (kind === "Sequence") {
    const seq = value as unknown[];
    for (let idx = 0; idx < seq.length; idx++) {
      const owned = reflectClone(seq[idx]);
      descentSet(owned, segments, cursor, valueToSet, bump);
      seq[idx] = owned;
    }
    return;
  }
  if (kind === "Class") {
    const rec = value as Record<string, unknown>;
    for (const name of Object.keys(rec)) {
      const slot = classSlot(value as object, name);
      if (name === key) {
        if (cursor.isTerminal(segments)) {
          applyToSlot(slot, valueToSet);
          bump();
        } else if (cursor.isGroupEnd(segments)) {
          descentSet(slot.get(), segments, cursor.nextGroup(), valueToSet, bump);
        } else {
          linearSet(slot.get(), segments, cursor.nextInGroup(), valueToSet, bump);
        }
      }
      descentSet(slot.get(), segments, cursor, valueToSet, bump);
    }
    return;
  }
  throw ManipulationError.valueAtPathSegmentInvalid(`unsupported value at recursive descent search segment ${label} (kind ${kindLabel(kind)})`);
}

export type { PathSelector };
