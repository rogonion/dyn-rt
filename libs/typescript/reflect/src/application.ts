// Reflect application: the whole-value use cases over native values (port of
// libs/rust/reflect/src/application.rs). Dispatches on `reflectRef` to the
// per-kind built-in adapters; each accessor is explicit and returns
// `undefined` on a kind mismatch instead of throwing (mirrors Rust's
// Option-returning trait methods).

import { reflectRef, reflectTypeName } from "./domain.js";
import { ReflectError } from "./error.js";
import { scalar, sequence, map, struct, unknown as unknownAdapter } from "./adapters/built_in/index.js";

// re-export the per-kind accessors so callers have one entrypoint
export { scalar, sequence, map, struct };
export { asSequence, seqLength, seqGet, seqSet, seqPush, seqDeleteIndex } from "./adapters/built_in/sequence.js";
export { asMap, mapGet, mapSet, mapDelete, mapContainsKey, mapKeys, mapLength } from "./adapters/built_in/map.js";
export { asClass, classFieldNames, classGet, classSet } from "./adapters/built_in/struct.js";
export { scalarNumber, scalarBigint, scalarBool, scalarString } from "./adapters/built_in/scalar.js";

// ---------------------------------------------------------------------------
// whole-value operations
// ---------------------------------------------------------------------------

/**
 * Deep clone of any value, dispatched through its kind (port of
 * `reflect_clone`). Sequences clone ELEMENT-WISE through each element's own
 * clone; maps and class instances clone field-wise; the prototype of a class
 * instance is kept. Infallible by contract.
 */
export function reflectClone<T>(value: T): T {
  switch (reflectRef(value)) {
    case "Scalar":
      return scalar.cloneScalar(value);
    case "Sequence":
      return sequence.cloneSequence(value as unknown[]) as T;
    case "Map":
      return map.cloneMap(value as Record<string, unknown>) as T;
    case "Class":
      return struct.cloneClass(value as object) as T;
    default:
      return unknownAdapter.cloneUnknown(value) as T;
  }
}

/**
 * A zero value for the given value's shape (port of `reflect_zero`):
 * `0`/`0n`/`false`/`""` for scalars, `[]` for sequences, `{}` for maps, a
 * same-prototype instance with zeroed fields for classes, `undefined` for
 * opaque values.
 */
export function reflectZero(value: unknown): unknown {
  switch (reflectRef(value)) {
    case "Scalar":
      return scalar.zeroScalar(value);
    case "Sequence":
      return sequence.zeroSequence();
    case "Map":
      return map.zeroMap();
    case "Class":
      return struct.zeroClass(value as object);
    default:
      return unknownAdapter.zeroUnknown();
  }
}

/**
 * Structural copy of `source` into the object/array `target`, in place (port
 * of `reflect_apply`). Map/class targets: keys absent from `source` are
 * removed, present keys are replaced with deep clones, the target keeps its
 * prototype. Sequence targets: elements are applied pairwise and the length
 * is set to the source's. Scalar targets cannot be mutated in place in TS —
 * assign through the parent's set instead; a scalar `source` into a container
 * target is a shape mismatch.
 */
export function reflectApply(target: object, source: unknown): void {
  const targetRef = reflectRef(target);
  const sourceRef = reflectRef(source);
  if (targetRef === "Sequence" && sourceRef === "Sequence") {
    const targetSeq = target as unknown[];
    const sourceSeq = source as unknown[];
    for (let index = 0; index < sourceSeq.length; index++) {
      const sourceItem = sourceSeq[index];
      if (index < targetSeq.length && typeof targetSeq[index] === "object" && targetSeq[index] !== null && typeof sourceItem === "object" && sourceItem !== null) {
        reflectApply(targetSeq[index] as object, sourceItem);
      } else {
        targetSeq[index] = reflectClone(sourceItem);
      }
    }
    targetSeq.length = sourceSeq.length;
    return;
  }
  if ((targetRef === "Map" || targetRef === "Class") && (sourceRef === "Map" || sourceRef === "Class")) {
    const targetMap = target as Record<string, unknown>;
    const sourceMap = source as Record<string, unknown>;
    for (const key of Object.keys(targetMap)) {
      if (!Object.prototype.hasOwnProperty.call(sourceMap, key)) {
        delete targetMap[key];
      }
    }
    for (const key of Object.keys(sourceMap)) {
      targetMap[key] = reflectClone(sourceMap[key]);
    }
    return;
  }
  throw ReflectError.shapeMismatch("reflectApply", reflectTypeName(target), reflectTypeName(source));
}

/**
 * Deterministic rendering of a value (port of `stable_string`): scalars render
 * plainly, sequences as `[a|b]`, maps as `{k:v,...}` (insertion order), class
 * instances as `Name#{field:value,...}`, Dates ISO, other opaque leaves as
 * their type name. Used e.g. for group-index signatures.
 */
export function stableString(value: unknown): string {
  switch (reflectRef(value)) {
    case "Scalar":
      return scalar.stableStringScalar(value);
    case "Sequence":
      return sequence.stableStringSequence(value as unknown[]);
    case "Map":
      return map.stableStringMap(value as Record<string, unknown>);
    case "Class":
      return struct.stableStringClass(value as object);
    default:
      return unknownAdapter.stableStringUnknown(value);
  }
}

/** The children of a container value: map values in key order, or sequence elements in order. */
export function children(value: unknown): unknown[] {
  switch (reflectRef(value)) {
    case "Sequence":
      return [...(value as unknown[])];
    case "Map":
      return Object.keys(value as Record<string, unknown>).map((key) => (value as Record<string, unknown>)[key]);
    default:
      return [];
  }
}

/**
 * Deep structural equality (port of the manipulation layer's `areEqual`):
 * primitives by `===`, arrays element-wise, maps/class instances key-wise
 * (class instances additionally require the same prototype), Dates by time,
 * Maps/Sets by entries, other opaque leaves never equal unless identical.
 */
export function areEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  const aRef = reflectRef(a);
  const bRef = reflectRef(b);
  if (aRef !== bRef) return false;
  switch (aRef) {
    case "Scalar":
      return false; // === already failed
    case "Sequence": {
      const aSeq = a as unknown[];
      const bSeq = b as unknown[];
      return aSeq.length === bSeq.length && aSeq.every((item, index) => areEqual(item, bSeq[index]));
    }
    case "Map":
    case "Class": {
      if (aRef === "Class" && Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
      const aMap = a as Record<string, unknown>;
      const bMap = b as Record<string, unknown>;
      const aKeys = Object.keys(aMap);
      const bKeys = Object.keys(bMap);
      return aKeys.length === bKeys.length && aKeys.every((key) => Object.prototype.hasOwnProperty.call(bMap, key) && areEqual(aMap[key], bMap[key]));
    }
    default: {
      if (a instanceof Date && b instanceof Date) return a.getTime() === b.getTime();
      if (a instanceof Map && b instanceof Map) {
        if (a.size !== b.size) return false;
        for (const [key, value] of a) {
          if (!b.has(key) || !areEqual(value, b.get(key))) return false;
        }
        return true;
      }
      if (a instanceof Set && b instanceof Set) {
        if (a.size !== b.size) return false;
        for (const item of a) {
          if (!b.has(item)) return false;
        }
        return true;
      }
      return false;
    }
  }
}
