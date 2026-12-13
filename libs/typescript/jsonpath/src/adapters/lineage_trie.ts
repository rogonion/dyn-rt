// The default LineageIndex adapter (port of
// libs/rust/jsonpath/src/adapters/lineage_trie.rs): a segment trie (the
// family tree) plus a recursive-descent index.
//
// The trie is keyed by rendered segment selectors with a sentinel edge at
// every `..` group boundary, so exact paths form direct lineage and descent
// patterns keep their own branch. The descent index additionally matches
// registered descent patterns (`$..book`, `$..book..price`, ...) by
// SUBSEQUENCE against a query's flattened segments (wildcards match any single
// segment). Children/descendants/relatives stay exact-trie.

import type { PathSelector, RecursiveDescentSegments } from "../domain/parse.ts";
import { renderSelector } from "../domain/parse.ts";
import type { PathPattern } from "../domain/registry.ts";
import { Direction, FindConfig, scoreCmp, scorePattern, selectorMatches, type LineageIndex, type LineageNode, type MatchHit } from "../domain/lineage.ts";

/** Sentinel trie edge for a `..` group boundary (contains NUL, so it can never collide with a rendered selector). */
const DESCENT_EDGE = "\0..";

/** Edge keys of a pattern in the lineage trie: each segment's rendered selector, with DESCENT_EDGE between descent groups. */
function lineageKeys(segments: RecursiveDescentSegments): string[] {
  const keys: string[] = [];
  segments.groups.forEach((group, groupIndex) => {
    if (groupIndex > 0) keys.push(DESCENT_EDGE);
    for (const segment of group.segments) keys.push(renderSelector(segment.selector));
  });
  return keys;
}

/** A registered pattern that involves recursive descent, indexed by its flattened segments sans root for subsequence matching. */
interface DescentEntry {
  name: string;
  canonical: string;
  segments: PathSelector[];
}

/** One trie node. Children are keyed by rendered selector; iteration sorts keys so subtree walks are deterministic regardless of insertion order (the Rust BTreeMap equivalent). */
class TrieNode {
  children = new Map<string, TrieNode>();
  entry: string | undefined;

  sortedChildKeys(): string[] {
    return [...this.children.keys()].sort();
  }

  /** Insert `name` at the path `keys`, creating intermediate nodes. */
  insert(keys: string[], name: string): void {
    if (keys.length === 0) {
      this.entry = name;
      return;
    }
    const key = keys[0]!;
    let child = this.children.get(key);
    if (child === undefined) {
      child = new TrieNode();
      this.children.set(key, child);
    }
    child.insert(keys.slice(1), name);
  }

  /** Remove `name`'s entry at the path `keys`, pruning emptied nodes. Returns true when this node became empty. */
  remove(keys: string[], name: string): boolean {
    if (keys.length === 0) {
      if (this.entry === name) this.entry = undefined;
      return this.entry === undefined && this.children.size === 0;
    }
    const key = keys[0]!;
    const child = this.children.get(key);
    if (child !== undefined) {
      if (child.remove(keys.slice(1), name)) {
        this.children.delete(key);
      }
    }
    return this.entry === undefined && this.children.size === 0;
  }

  /** Walk as far as possible along `keys`; returns the deepest node reached and its depth. */
  walk(keys: string[]): { node: TrieNode; depth: number } {
    let node: TrieNode = this;
    let depth = 0;
    for (const key of keys) {
      const child = node.children.get(key);
      if (child === undefined) break;
      node = child;
      depth += 1;
    }
    return { node, depth };
  }

  /** DFS pre-order snapshot of the subtree into a LineageNode. */
  snapshot(edge: string): LineageNode {
    return {
      edge,
      entry: this.entry,
      children: this.sortedChildKeys().map((key) => this.children.get(key)!.snapshot(key)),
    };
  }

  /** DFS pre-order collect of entry names. */
  collectLinear(out: string[]): void {
    if (this.entry !== undefined) out.push(this.entry);
    for (const key of this.sortedChildKeys()) {
      this.children.get(key)!.collectLinear(out);
    }
  }
}

type Hit = [delta: number, name: string, canonical: string];

function cmpHit(a: Hit, b: Hit): number {
  return a[0] - b[0] || (a[2] < b[2] ? -1 : a[2] > b[2] ? 1 : 0);
}

/**
 * The default LineageIndex: segment trie + descent index, fed through the
 * onSet/onRemove hooks.
 */
export class TrieLineageIndex implements LineageIndex {
  private root = new TrieNode();
  /** name -> pattern, for hook bookkeeping and stable matching order */
  private byName = new Map<string, PathPattern>();
  /** registration order (stable tie-break for matching) */
  private order: string[] = [];
  /** registered patterns that contain `..` */
  private descents: DescentEntry[] = [];

  onSet(name: string, pattern: PathPattern): void {
    // re-set of an existing name with a different pattern: drop the old index entries first
    const old = this.byName.get(name);
    if (old !== undefined) {
      if (old.canonical !== pattern.canonical) {
        this.root.remove(lineageKeys(old.segments), name);
        this.descents = this.descents.filter((entry) => entry.name !== name);
      }
    } else {
      this.order.push(name);
    }
    this.root.insert(lineageKeys(pattern.segments), name);
    const descents = Math.max(0, pattern.segments.groups.length - 1);
    if (descents > 0) {
      const segments = pattern
        .flat()
        .slice(1) // drop the root
        .map((segment) => segment.selector);
      this.descents.push({ name, canonical: pattern.canonical, segments });
    }
    this.byName.set(name, pattern);
  }

  onRemove(name: string, pattern: PathPattern): void {
    this.root.remove(lineageKeys(pattern.segments), name);
    this.descents = this.descents.filter((entry) => entry.name !== name);
    this.byName.delete(name);
    this.order = this.order.filter((entry) => entry !== name);
  }

  selfEntry(pattern: PathPattern): string | undefined {
    for (const [name, registered] of this.byName) {
      if (registered.canonical === pattern.canonical) return name;
    }
    return undefined;
  }

  ancestors(pattern: PathPattern): string[] {
    const hits = this.ancestorHits(pattern);
    hits.sort(cmpHit);
    return hits.map((hit) => hit[1]);
  }

  descendants(pattern: PathPattern): string[] {
    const hits = this.descendantHits(pattern);
    hits.sort(cmpHit);
    return hits.map((hit) => hit[1]);
  }

  parent(pattern: PathPattern): string | undefined {
    const hits = this.ancestorHits(pattern);
    hits.sort(cmpHit);
    return hits.find((hit) => hit[0] === 1)?.[1];
  }

  children(pattern: PathPattern): string[] {
    const keys = lineageKeys(pattern.segments);
    const { node, depth } = this.root.walk(keys);
    const names: string[] = [];
    if (depth === keys.length) {
      for (const key of node.sortedChildKeys()) {
        const child = node.children.get(key)!;
        if (child.entry !== undefined) names.push(child.entry);
      }
    }
    names.sort((a, b) => {
      const ca = this.byName.get(a)!.canonical;
      const cb = this.byName.get(b)!.canonical;
      return ca < cb ? -1 : ca > cb ? 1 : 0;
    });
    return names;
  }

  relatives(pattern: PathPattern): string[] {
    const keys = lineageKeys(pattern.segments);
    const names: string[] = [];
    if (keys.length >= 2) {
      const { node: parentNode, depth: parentDepth } = this.root.walk(keys.slice(0, -1));
      if (parentDepth === keys.length - 1) {
        const selfEdge = keys[keys.length - 1]!;
        for (const key of parentNode.sortedChildKeys()) {
          if (key === selfEdge) continue;
          const child = parentNode.children.get(key)!;
          if (child.entry !== undefined) names.push(child.entry);
        }
      }
    }
    names.sort((a, b) => {
      const ca = this.byName.get(a)!.canonical;
      const cb = this.byName.get(b)!.canonical;
      return ca < cb ? -1 : ca > cb ? 1 : 0;
    });
    return names;
  }

  find(pattern: PathPattern, config: FindConfig): string[] {
    const hits: Hit[] = [];
    if (config.includeSelf) {
      const self = this.selfEntry(pattern);
      if (self !== undefined) {
        hits.push([0, self, this.byName.get(self)!.canonical]);
      }
      // descent patterns that match the query path itself also count as self
      const flat = pattern.flat();
      const hay = flat.slice(1);
      for (const descent of this.descents) {
        const consumed = subsequenceEnd(descent.segments, hay);
        if (consumed !== undefined && flat.length - (consumed + 1) === 0) {
          hits.push([0, descent.name, descent.canonical]);
        }
      }
    }
    if (config.direction === Direction.Up || config.direction === Direction.Both) {
      hits.push(...this.ancestorHits(pattern));
    }
    if (config.direction === Direction.Down || config.direction === Direction.Both) {
      hits.push(...this.descendantHits(pattern));
    }
    const filtered = config.maxDepth !== undefined ? hits.filter((hit) => hit[0] <= config.maxDepth!) : hits;
    filtered.sort(cmpHit);
    return filtered.map((hit) => hit[1]);
  }

  matching(path: RecursiveDescentSegments): MatchHit[] {
    const hits: MatchHit[] = [];
    for (const name of this.order) {
      const pattern = this.byName.get(name)!;
      const score = scorePattern(pattern, path);
      if (score !== undefined) {
        hits.push({ name, score, extend: {} });
      }
    }
    // best score first (stable: registration order breaks ties — Array.sort is stable)
    hits.sort((a, b) => scoreCmp(b.score, a.score));
    return hits;
  }

  tree(): LineageNode {
    return this.root.snapshot("");
  }

  linear(): string[] {
    const out: string[] = [];
    this.root.collectLinear(out);
    return out;
  }

  /** Ancestor hits as (delta, name, canonical), shared by ancestors and find. */
  private ancestorHits(pattern: PathPattern): Hit[] {
    const keys = lineageKeys(pattern.segments);
    const hits: Hit[] = [];
    let node: TrieNode = this.root;
    for (let depth = 1; depth < keys.length; depth++) {
      const child = node.children.get(keys[depth - 1]!);
      if (child === undefined) break;
      if (child.entry !== undefined) {
        const name = child.entry;
        hits.push([keys.length - depth, name, this.byName.get(name)!.canonical]);
      }
      node = child;
    }
    const flat = pattern.flat();
    const hay = flat.slice(1);
    for (const descent of this.descents) {
      const consumed = subsequenceEnd(descent.segments, hay);
      if (consumed !== undefined) {
        const effectiveLen = consumed + 1;
        const delta = Math.max(0, flat.length - effectiveLen);
        if (delta >= 1) {
          hits.push([delta, descent.name, descent.canonical]);
        }
      }
    }
    return hits;
  }

  /** Descendant hits as (delta, name, canonical), shared by descendants and find. */
  private descendantHits(pattern: PathPattern): Hit[] {
    const keys = lineageKeys(pattern.segments);
    const hits: Hit[] = [];
    const { node, depth } = this.root.walk(keys);
    if (depth === keys.length) {
      this.collectSubtree(node, depth, keys.length, hits);
    }
    return hits;
  }

  /** DFS collect of the subtree entries with their distance from `base`. */
  private collectSubtree(node: TrieNode, depth: number, base: number, hits: Hit[]): void {
    for (const key of node.sortedChildKeys()) {
      const child = node.children.get(key)!;
      if (child.entry !== undefined) {
        const name = child.entry;
        hits.push([depth + 1 - base, name, this.byName.get(name)!.canonical]);
      }
      this.collectSubtree(child, depth + 1, base, hits);
    }
  }
}

/**
 * Subsequence match of `needle` against `hay` (wildcards in the needle match
 * any single hay element). Returns the number of hay elements consumed up to
 * and including the last matched one, or undefined.
 */
function subsequenceEnd(needle: PathSelector[], hay: { selector: PathSelector }[]): number | undefined {
  let consumed = 0;
  let rest = hay[Symbol.iterator]();
  for (const wanted of needle) {
    let matched = false;
    for (const candidate of rest) {
      consumed += 1;
      if (selectorMatches(wanted, candidate.selector)) {
        matched = true;
        break;
      }
    }
    if (!matched) return undefined;
  }
  return consumed;
}
