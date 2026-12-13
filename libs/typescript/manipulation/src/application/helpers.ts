// Shared traversal helpers for the get/set/delete use cases (port of
// libs/rust/manipulation/src/application/mod.rs).
//
// TS note: there are no indirections/enum-Some payloads at runtime (values
// are plain references), so the Rust `unwrap`/`unwrap_mut` are unnecessary here;
// TS object keys are always strings, so `keyMatches` is plain equality.

import type { PathSegment, PathSelector, RecursiveDescentSegments, SliceSelector } from "@dyn-rt/jsonpath";
import { reflectRef, reflectZero } from "@dyn-rt/reflect";
import type { ReflectKind } from "@dyn-rt/reflect";
import { ManipulationError } from "../error.ts";

// ---------------------------------------------------------------------------
// path helpers
// ---------------------------------------------------------------------------

/** Resolves a (possibly negative) path index against a sequence length. Negative indices count from the end (`-1` = last). */
export function resolveIndex(index: number, len: number): number {
  if (index >= 0) {
    if (index >= len) {
      throw ManipulationError.valueAtPathSegmentInvalid(`index ${index} out of range (length ${len})`);
    }
    return index;
  }
  const idx = len + index;
  if (idx < 0) {
    throw ManipulationError.valueAtPathSegmentInvalid(`index ${index} out of range (length ${len})`);
  }
  return idx;
}

/** Like resolveIndex, but a non-negative index at or past the end is allowed (set expands the sequence); only negative-out-of-range errors. */
export function resolveSetIndex(index: number, len: number): number {
  if (index >= 0) return index;
  return resolveIndex(index, len);
}

/** Expands a slice selector `[start:end:step]` into element indices, mirroring go's bounds behavior (an explicit out-of-range bound is an error; a non-positive step behaves as step 1). */
export function sliceIndices(slice: SliceSelector, len: number): number[] {
  const resolveBound = (bound: number, isStart: boolean): number => {
    if (bound >= 0) {
      if (bound >= len) {
        throw ManipulationError.pathSegmentInvalid(`slice bound ${bound} out of range (length ${len})${isStart ? " (start)" : " (end)"}`);
      }
      return bound;
    }
    const v = len + bound;
    if (v < 0) {
      throw ManipulationError.pathSegmentInvalid(`slice bound ${bound} out of range (length ${len})`);
    }
    return v;
  };

  const start = slice.start !== undefined ? resolveBound(slice.start, true) : 0;
  let step = 1;
  if (slice.step !== undefined && slice.step > 0) {
    if (slice.step >= len) {
      throw ManipulationError.pathSegmentInvalid(`slice step ${slice.step} out of range (length ${len})`);
    }
    step = slice.step;
  }
  const end = slice.end !== undefined ? resolveBound(slice.end, false) : len;

  const indices: number[] = [];
  let i = start;
  while (i < end) {
    if (i < len) indices.push(i);
    i += step;
  }
  return indices;
}

/** A class field addressed by a selector: keys by name; non-negative indices by positional field name ("0", "1", ...). */
export function structFieldBySelector(value: object, selector: PathSelector): unknown {
  const rec = value as Record<string, unknown>;
  if (selector.kind === "Key") return rec[selector.key];
  if (selector.kind === "Index" && selector.index >= 0) return rec[String(selector.index)];
  return undefined;
}

/** Resolves the sequence-targeting members of a union selector into concrete indices: index members (negatives resolved against `len`), slice members expanded via sliceIndices, wildcard members expand to all indices. */
export function unionMemberIndices(members: PathSegment[], len: number): number[] {
  const indices: number[] = [];
  for (const member of members) {
    if (member.selector.kind === "Index") {
      try {
        indices.push(resolveIndex(member.selector.index, len));
      } catch {
        // out-of-range union index members are skipped (go behavior)
      }
    } else if (member.selector.kind === "Slice") {
      indices.push(...sliceIndices(member.selector.slice, len));
    } else if (member.selector.kind === "Wildcard") {
      indices.push(...Array.from({ length: len }, (_, i) => i));
    }
  }
  return indices;
}

/** Whether a map key equals a path key string (TS object keys are strings, so this is plain equality — no key conversion, like the Rust side). */
export function keyMatches(mapKey: string, key: string): boolean {
  return mapKey === key;
}

/** The child values of a container (map values, sequence elements, class fields) — used by the wildcard selector. */
export function children(value: unknown): unknown[] {
  const kind = reflectRef(value);
  if (kind === "Map" || kind === "Class") return Object.values(value as Record<string, unknown>);
  if (kind === "Sequence") return [...(value as unknown[])];
  throw ManipulationError.pathSegmentInvalid(`wildcard selector unsupported for kind ${kindLabel(kind)}`);
}

export function kindLabel(kind: ReflectKind): string {
  switch (kind) {
    case "Scalar":
      return "scalar";
    case "Sequence":
      return "sequence";
    case "Map":
      return "map";
    case "Class":
      return "struct";
    case "Enum":
      return "enum";
    case "Indirection":
      return "indirection";
    default:
      return "unknown";
  }
}

/** The selector's label for error messages. */
export function selectorLabel(selector: PathSelector): string {
  switch (selector.kind) {
    case "Unrecognized":
      return "<unrecognized>";
    case "Root":
      return "$";
    case "Wildcard":
      return "*";
    case "Key":
      return `key ${JSON.stringify(selector.key)}`;
    case "Index":
      return `index [${selector.index}]`;
    case "Slice":
      return `slice ${JSON.stringify(selector.slice)}`;
    case "Union":
      return `union [${selector.members.map((m) => selectorLabel(m.selector)).join(", ")}]`;
  }
}

/** Whether the segments hold anything at all (a lone `$` still has a root segment; a completely empty parse is treated as the root). */
export function isRootOnly(segments: RecursiveDescentSegments): boolean {
  return (
    segments.groups.length === 0 ||
    (segments.groups.length === 1 && segments.groups[0]!.segments.length === 0) ||
    (segments.groups.length === 1 && segments.groups[0]!.segments.length === 1 && segments.groups[0]!.segments[0]!.selector.kind === "Root")
  );
}

/**
 * A default value for creating missing structures during set: the zero of an
 * existing element when the sequence is non-empty, else `null` (TS has no
 * static element-type info on arrays; the Rust side uses the element's
 * TypeInfo constructor).
 */
export function defaultSequenceElement(seq: unknown[]): unknown {
  if (seq.length === 0) return null;
  return reflectZero(seq[seq.length - 1]);
}
