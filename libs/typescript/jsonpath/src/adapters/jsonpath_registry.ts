// The default PathRegistry adapter (port of
// libs/rust/jsonpath/src/adapters/jsonpath_registry.rs): the ordered entries
// vec and a LineageIndex kept as SEPARATE structures, wired together through
// the index's onSet/onRemove hooks on every mutation. Pass any LineageIndex
// implementation via the constructor; a merged single-structure adapter can
// implement the port directly instead.

import type { LineageIndex } from "../domain/lineage.ts";
import { PathPattern, PathRegistryError, SetMode, type PathEntry, type PathRegistry } from "../domain/registry.ts";
import { TrieLineageIndex } from "./lineage_trie.ts";

/**
 * The default PathRegistry port implementation: an insertion-ordered entries
 * array plus a lineage index (the trie by default).
 */
export class JsonPathRegistry<V = void, L extends LineageIndex = TrieLineageIndex> implements PathRegistry<V> {
  private entries: PathEntry<V>[] = [];
  private index: L;

  constructor(index?: L) {
    this.index = index ?? (new TrieLineageIndex() as unknown as L);
  }

  static new<V>(): JsonPathRegistry<V, TrieLineageIndex> {
    return new JsonPathRegistry<V, TrieLineageIndex>(new TrieLineageIndex());
  }

  /** The lineage index in use (exposed for direct queries/snapshots). */
  getIndex(): L {
    return this.index;
  }

  set(name: string, pattern: PathPattern, value: V, mode: SetMode): void {
    const alias = this.entries.find((entry) => entry.pattern.canonical === pattern.canonical && entry.name !== name);
    if (alias !== undefined) {
      throw PathRegistryError.alreadyExists(`canonical path ${pattern.canonical} is already registered as ${JSON.stringify(alias.name)}`);
    }
    const position = this.entries.findIndex((entry) => entry.name === name);
    if (position >= 0) {
      if (mode === SetMode.FailIfExists) {
        throw PathRegistryError.alreadyExists(name);
      }
      // Override: keep the index in sync — a changed canonical path is a
      // remove + set; an unchanged one is a plain refresh
      const existing = this.entries[position]!;
      if (existing.pattern.canonical !== pattern.canonical) {
        this.index.onRemove(name, existing.pattern);
        existing.pattern = pattern;
        this.index.onSet(name, pattern);
      } else {
        this.index.onSet(name, pattern);
      }
      existing.value = value;
      return;
    }
    this.entries.push({ name, pattern, value });
    this.index.onSet(name, pattern);
  }

  get(name: string): PathEntry<V> | undefined {
    return this.entries.find((entry) => entry.name === name);
  }

  findCanonical(canonical: string): PathEntry<V> | undefined {
    return this.entries.find((entry) => entry.pattern.canonical === canonical);
  }

  remove(name: string): PathEntry<V> | undefined {
    const position = this.entries.findIndex((entry) => entry.name === name);
    if (position < 0) return undefined;
    const [removed] = this.entries.splice(position, 1);
    this.index.onRemove(name, removed!.pattern);
    return removed;
  }

  len(): number {
    return this.entries.length;
  }

  isEmpty(): boolean {
    return this.entries.length === 0;
  }

  iter(): PathEntry<V>[] {
    return [...this.entries];
  }

  names(): string[] {
    return this.entries.map((entry) => entry.name);
  }

  lineage(): LineageIndex {
    return this.index;
  }
}
