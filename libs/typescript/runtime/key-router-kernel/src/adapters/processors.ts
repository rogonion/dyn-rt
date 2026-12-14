// The DEFAULT built-in [`LookupProcessor`] implementations (ADR 0023/0024,
// registered by [`KeyRegistry`]'s constructor), port of
// libs/rust/runtime/key-router-kernel/src/adapters/processors.rs:
// - `HashmapLookupProcessor` — the default: identity canonicalization and
//   exact full-comparison lookup in the central map. Works for ANY hashable
//   value (numbers, booleans, strings, sequences, maps, …).
// - `JsonpathLookupProcessor` — keys are JSONPath strings: canonicalized
//   to the pattern's canonical form at registration, matched at lookup time
//   by lineage/score (exact < wildcard < descent < root-level) against a
//   `JsonPathRegistry` index fed by the change hooks.
// - `TypeLookupProcessor` — keys are canonical type keys
//   (`typeKeyOf`, e.g. `"i64"`, `"map"`): exact string match, so rules can
//   key on the TYPE of a value instead of a path.

import { JsonPathRegistry, PathPattern, PathRegistryError, RegexPathTokenizer, SetMode, parsePath } from "@dyn-rt/jsonpath";
import { scalarBool, scalarNumber, scalarString } from "@dyn-rt/reflect";

import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, TYPE_PROCESSOR } from "../domain/kernel.ts";
import { LookupKey } from "../domain/kernel.ts";
import type { LookupProcessor, RegistryEntries } from "../domain/processor.ts";
import { KeyRouterError } from "../error.ts";

/** Whether `key` is a genuine string: string scalar present and no number/bool scalar. (TS values are native, so `typeof === "string"` is exact; the scalar checks mirror the Rust wire-enum guard.) */
function isStringKey(key: LookupKey): boolean {
  return scalarString(key.value) !== undefined && scalarNumber(key.value) === undefined && scalarBool(key.value) === undefined;
}

/** The default processor: exact hashmap lookup by full value comparison. */
export class HashmapLookupProcessor implements LookupProcessor {
  static new(): HashmapLookupProcessor {
    return new HashmapLookupProcessor();
  }

  processorType(): string {
    return HASHMAP_PROCESSOR;
  }

  canonicalize(key: LookupKey): LookupKey {
    // identity: the central map's own canonical form is the canonical key
    return key;
  }

  onRegistered(_name: string, _key: LookupKey): void {
    // no index needed — lookup reads the central map directly
  }

  onRemoved(_name: string, _key: LookupKey): void {
    // no index needed
  }

  lookup(query: LookupKey, entries: RegistryEntries): LookupKey[] {
    return entries.get(query) !== undefined ? [query] : [];
  }
}

/**
 * The jsonpath processor: keys are JSONPath pattern strings. Registration
 * canonicalizes via [`PathPattern`] (so `$.a` and `$['a']` are the same
 * canonical key and collide under `FailIfExists`); the change hooks keep a
 * `JsonPathRegistry<LookupKey>` index (pattern -> canonical key); lookup
 * parses the query and score-matches it against that index.
 */
export class JsonpathLookupProcessor implements LookupProcessor {
  private readonly index = JsonPathRegistry.new<LookupKey>();
  private readonly tokenizer = new RegexPathTokenizer();

  static new(): JsonpathLookupProcessor {
    return new JsonpathLookupProcessor();
  }

  /** Parses `key` as a JSONPath and returns its canonical form as a key. */
  private canonicalKey(key: LookupKey): LookupKey {
    if (!isStringKey(key)) {
      throw KeyRouterError.registry(`jsonpath processor keys must be strings, got '${key.stableString()}'`);
    }
    const path = scalarString(key.value)!;
    try {
      const pattern = PathPattern.new(parsePath(this.tokenizer, path));
      return LookupKey.new(pattern.canonical);
    } catch (err) {
      if (err instanceof PathRegistryError) {
        throw KeyRouterError.fromPathRegistryError(err);
      }
      throw err;
    }
  }

  processorType(): string {
    return JSONPATH_PROCESSOR;
  }

  canonicalize(key: LookupKey): LookupKey {
    return this.canonicalKey(key);
  }

  onRegistered(name: string, key: LookupKey): void {
    // hooks fire for EVERY registration (all processors maintain their
    // index); keys that are not strings are not this processor's kind —
    // skip them (canonicalize is the strict gate for jsonpath keys)
    if (!isStringKey(key)) {
      return;
    }
    const path = scalarString(key.value)!;
    // a string that is not a valid path is a foreign key (registered
    // under another processor) — skip it; canonicalize is the strict gate
    let pattern: PathPattern;
    try {
      pattern = PathPattern.new(parsePath(this.tokenizer, path));
    } catch {
      return;
    }
    // Override: the central map already enforced the register mode; the
    // index just mirrors the current (name -> canonical key) state
    try {
      this.index.set(name, pattern, key, SetMode.Override);
    } catch (err) {
      if (err instanceof PathRegistryError) {
        throw KeyRouterError.fromPathRegistryError(err);
      }
      throw err;
    }
  }

  onRemoved(name: string, _key: LookupKey): void {
    this.index.remove(name);
  }

  lookup(query: LookupKey, _entries: RegistryEntries): LookupKey[] {
    if (!isStringKey(query)) {
      return [];
    }
    const path = scalarString(query.value)!;
    const parsed = parsePath(this.tokenizer, path);
    return this.index
      .lineage()
      .matching(parsed)
      .flatMap((hit) => {
        const entry = this.index.get(hit.name);
        return entry !== undefined ? [entry.value] : [];
      });
  }
}

/**
 * The type (typeid) processor: keys are canonical type-key strings
 * (`typeKeyOf`); identity canonicalization (string keys only) and exact
 * match in the central map — like the hashmap processor, but restricted to
 * string type keys so the two never collide.
 */
export class TypeLookupProcessor implements LookupProcessor {
  static new(): TypeLookupProcessor {
    return new TypeLookupProcessor();
  }

  processorType(): string {
    return TYPE_PROCESSOR;
  }

  canonicalize(key: LookupKey): LookupKey {
    if (!isStringKey(key)) {
      throw KeyRouterError.registry(`type processor keys must be type-key strings, got '${key.stableString()}'`);
    }
    return key;
  }

  onRegistered(_name: string, _key: LookupKey): void {
    // no index needed
  }

  onRemoved(_name: string, _key: LookupKey): void {
    // no index needed
  }

  lookup(query: LookupKey, entries: RegistryEntries): LookupKey[] {
    if (!isStringKey(query)) {
      return [];
    }
    return entries.get(query) !== undefined ? [query] : [];
  }
}
