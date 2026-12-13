// `DynObject`: the stateful entrypoint wrapper over the pure get / set / delete
// / forEach use cases (port of libs/rust/manipulation/src/application/object.rs —
// the analogue of go's `object.Object` / js's `JSObject`, named `DynObject`
// because `Object` clashes with the global). Wraps a source value — shared
// (read-only) or mutable — and accepts a JSONPath in any representation (text,
// parsed segment(s)), so callers do not have to parse paths themselves.

import { RegexPathTokenizer, parsePath, type RecursiveDescentSegment, type RecursiveDescentSegments } from "@dyn-rt/jsonpath";
import { reflectClone } from "@dyn-rt/reflect";
import { deleteAt } from "./delete.ts";
import { forEach } from "./for_each.ts";
import { get } from "./get.ts";
import { set } from "./set.ts";
import { ManipulationError } from "../error.ts";

/** A JSONPath in any accepted representation: text (parsed on the spot via the regex tokenizer), a single parsed segment, or parsed segments. */
export type PathInput = string | RecursiveDescentSegment | RecursiveDescentSegments;

function resolvePath(path: PathInput): RecursiveDescentSegments {
  if (typeof path === "string") return parsePath(new RegexPathTokenizer(), path);
  if ("segments" in path && !("groups" in path)) return { groups: [path as RecursiveDescentSegment] };
  return path as RecursiveDescentSegments;
}

/**
 * The manipulation entrypoint: a source value (shared or mutable), with
 * `get` / `set` / `delete` / `forEach` methods taking a JSONPath in any
 * PathInput representation. Thin wrapper over the pure application use cases.
 */
export class DynObject {
  private sourceValue: unknown;
  private readOnlyFlag: boolean;

  private constructor(sourceValue: unknown, readOnly: boolean) {
    this.sourceValue = sourceValue;
    this.readOnlyFlag = readOnly;
  }

  /** Wrap a mutable source. */
  static new(source: unknown): DynObject {
    return new DynObject(source, false);
  }

  /** Wrap a shared (read-only) source; `set`/`delete` on it fail. */
  static readOnly(source: unknown): DynObject {
    return new DynObject(source, true);
  }

  /** Wrap an owned source (no external owner needed). */
  static owned(source: unknown): DynObject {
    return new DynObject(reflectClone(source), false);
  }

  /** The wrapped source. */
  get source(): unknown {
    return this.sourceValue;
  }

  /** Consume the wrapper, returning a deep clone of the source. */
  intoSource(): unknown {
    return reflectClone(this.sourceValue);
  }

  private mutableSource(): unknown {
    if (this.readOnlyFlag) {
      throw ManipulationError.valueAtPathSegmentInvalid("cannot mutate a read-only source (DynObject.readOnly)");
    }
    return this.sourceValue;
  }

  /** Get the value(s) at `path`. */
  get(path: PathInput): unknown[] {
    return get(this.sourceValue, resolvePath(path));
  }

  /** Set `value` at `path`; returns how many values were set. */
  set(path: PathInput, value: unknown): number {
    const source = this.mutableSource();
    if (typeof source === "object" && source !== null) {
      return set(source, resolvePath(path), value);
    }
    // scalar root: replace only when the path is root-only
    const segments = resolvePath(path);
    if (segments.groups.length === 0 || (segments.groups.length === 1 && segments.groups[0]!.segments.length <= 1)) {
      this.sourceValue = reflectClone(value);
      return 1;
    }
    return set(source, segments, value);
  }

  /** Delete the value(s) at `path`; returns how many were deleted. */
  delete(path: PathInput): number {
    const source = this.mutableSource();
    return deleteAt(source, resolvePath(path));
  }

  /** Call `callback` for each value found at `path`; a `false` return terminates the walk. */
  forEach(path: PathInput, callback: (value: unknown) => boolean): void {
    forEach(this.sourceValue, resolvePath(path), callback);
  }
}
