// The PathRegistry domain vocabulary (port of
// libs/rust/jsonpath/src/domain/registry.rs): a named, insertion-ordered
// store of canonical JSONPath patterns with a LineageIndex attached. The
// `PathRegistry` interface (the port) is defined here; implementations live in
// the module's adapters.

import { renderSegments, type RecursiveDescentSegments, type PathSegment } from "./parse.ts";
import type { LineageIndex } from "./lineage.ts";

/** Errors of the PathRegistry (TS port throws this class instead of Rust's Result). */
export class PathRegistryError extends Error {
  readonly kind: "InvalidPath" | "AlreadyExists" | "NotFound";
  private constructor(kind: "InvalidPath" | "AlreadyExists" | "NotFound", message: string) {
    super(message);
    this.name = "PathRegistryError";
    this.kind = kind;
  }
  /** The path does not parse to a fully recognized AST (missing root, or an unrecognized selector). */
  static invalidPath(message: string): PathRegistryError {
    return new PathRegistryError("InvalidPath", `invalid path: ${message}`);
  }
  /** `SetMode.FailIfExists` and the name (or the canonical path) is taken. */
  static alreadyExists(message: string): PathRegistryError {
    return new PathRegistryError("AlreadyExists", `path registry entry already exists: ${message}`);
  }
  /** No entry with this name. */
  static notFound(message: string): PathRegistryError {
    return new PathRegistryError("NotFound", `path registry entry not found: ${message}`);
  }
}

/** Flatten descent groups into one segment list. */
export function flatten(segments: RecursiveDescentSegments): PathSegment[] {
  return segments.groups.flatMap((group) => group.segments);
}

/**
 * A compiled JSONPath pattern, stored canonically: `canonical` is the rendered
 * AST, so `$['a']['b']` and `$.a.b` are the same pattern.
 */
export class PathPattern {
  readonly segments: RecursiveDescentSegments;
  readonly canonical: string;

  private constructor(segments: RecursiveDescentSegments, canonical: string) {
    this.segments = segments;
    this.canonical = canonical;
  }

  /** Build a pattern from parsed segments, rejecting invalid paths: the first segment must be the root and no selector may be `Unrecognized`. */
  static new(segments: RecursiveDescentSegments): PathPattern {
    const flat = flatten(segments);
    const first = flat[0];
    if (first === undefined || first.selector.kind !== "Root") {
      throw PathRegistryError.invalidPath(`path must start at the root $: ${renderSegments(segments)}`);
    }
    for (const segment of flat) {
      if (segment.selector.kind === "Unrecognized") {
        throw PathRegistryError.invalidPath(`unrecognized selector in ${renderSegments(segments)}`);
      }
      // filter expressions (`[?(...)]`) parse as plain bracket keys; the registry deliberately does not support them
      if (segment.selector.kind === "Key" && segment.selector.key.startsWith("?")) {
        throw PathRegistryError.invalidPath(`filter selectors are not supported in ${renderSegments(segments)}`);
      }
    }
    return new PathPattern(segments, renderSegments(segments));
  }

  /** The pattern's segments flattened across descent groups. */
  flat(): PathSegment[] {
    return flatten(this.segments);
  }
}

/** How PathRegistry.set treats an existing entry. */
export const SetMode = {
  /** Error if the name (or canonical path) is already registered. */
  FailIfExists: "FailIfExists" as const,
  /** Replace the existing entry's pattern+value in place (order preserved). */
  Override: "Override" as const,
};
export type SetMode = (typeof SetMode)[keyof typeof SetMode];

/** One registry entry: a name, its canonical pattern, and a payload value (the registry is generic so converter/validator registries, named-path stores, subscription tables etc. can all reuse it). */
export interface PathEntry<V> {
  name: string;
  pattern: PathPattern;
  value: V;
}

/**
 * Port: a named, insertion-ordered registry of canonical path patterns with
 * a LineageIndex attached. Iteration follows insertion order — the defined
 * ordering so output is identical across Rust and TS. Implementations live in
 * adapters (JsonPathRegistry keeps entries + index as separate structures).
 */
export interface PathRegistry<V = void> {
  /** Register `pattern` under `name`. `FailIfExists` errors when the name or the canonical path is taken (by any entry); `Override` replaces the same-named entry in place. A canonical path owned by a DIFFERENT name is always an error. */
  set(name: string, pattern: PathPattern, value: V, mode: SetMode): void;
  get(name: string): PathEntry<V> | undefined;
  findCanonical(canonical: string): PathEntry<V> | undefined;
  remove(name: string): PathEntry<V> | undefined;
  len(): number;
  isEmpty(): boolean;
  iter(): PathEntry<V>[];
  names(): string[];
  /** The lineage index over this registry's patterns, kept in sync by the implementation. */
  lineage(): LineageIndex;
}
