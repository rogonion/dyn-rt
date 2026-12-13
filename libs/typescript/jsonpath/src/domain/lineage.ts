// The lineage domain (port of libs/rust/jsonpath/src/domain/lineage.rs):
// everything beyond maintaining the ordered path entries of a PathRegistry —
// the family tree of registered patterns (parent/ancestors/children/
// descendants/relatives, configured find) and kind-aware score matching of
// a concrete path. The LineageIndex port is defined here; the default adapter
// is adapters/lineage_trie.ts (TrieLineageIndex).

import type { PathSegment, PathSelector, RecursiveDescentSegments, SliceSelector } from "./parse.ts";
import type { PathPattern } from "./registry.ts";
import { flatten } from "./registry.ts";

/** Direction of a LineageIndex.find call. */
export const Direction = {
  /** Parents onward (ancestors). */
  Up: "Up" as const,
  /** Children downward (descendants). */
  Down: "Down" as const,
  /** Both directions, optionally including the query path itself. */
  Both: "Both" as const,
};
export type Direction = (typeof Direction)[keyof typeof Direction];

/** Configuration for LineageIndex.find. */
export class FindConfig {
  direction: Direction;
  /** Include the entry whose pattern equals the query path. */
  includeSelf: boolean;
  /** Maximum pattern-length distance from the query path. */
  maxDepth: number | undefined;

  constructor(direction: Direction) {
    this.direction = direction;
    this.includeSelf = true;
    this.maxDepth = undefined;
  }

  static new(direction: Direction): FindConfig {
    return new FindConfig(direction);
  }

  withIncludeSelf(include: boolean): this {
    this.includeSelf = include;
    return this;
  }

  withMaxDepth(maxDepth: number): this {
    this.maxDepth = maxDepth;
    return this;
  }
}

/** One node of a LineageIndex.tree snapshot: the rendered selector of the edge from the parent (empty for the virtual root), the entry name whose pattern ends exactly here (if any), and the children sorted by edge. */
export interface LineageNode {
  edge: string;
  entry: string | undefined;
  children: LineageNode[];
}

/**
 * The core fields that explain a match score (best first): tier (exact <
 * wildcard < descent < root-level), then more literal segments, then fewer
 * wildcards, then longer patterns.
 */
export interface ScoreFields {
  /** 0 = exact literals only, 1 = wildcard involved, 2 = recursive descent involved, 3 = root-level pattern (`$`, `$[*]`, `$.*` — matches every path, least specific). */
  tier: number;
  literals: number;
  wildcards: number;
  patternLen: number;
}

function cmpNum(a: number, b: number): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Port of the Rust `Ord for ScoreFields`: positive when `a` scores BETTER than `b` (lower tier first, then more literals, fewer wildcards, longer pattern). */
export function scoreCmp(a: ScoreFields, b: ScoreFields): number {
  return cmpNum(b.tier, a.tier) || cmpNum(a.literals, b.literals) || cmpNum(b.wildcards, a.wildcards) || cmpNum(a.patternLen, b.patternLen);
}

/** One hit of LineageIndex.matching: the entry name, the core score fields, and an open `extend` map for adapter-plugged scoring metadata. */
export interface MatchHit {
  name: string;
  score: ScoreFields;
  extend: Record<string, unknown>;
}

/**
 * Port: a lineage index over a PathRegistry's patterns. All query methods
 * return entry NAMES (resolve them via PathRegistry.get), nearest first
 * (smallest pattern-length distance, ties broken by canonical path) — a
 * lineage reads parent -> grandparent -> ..., not insertion order.
 */
export interface LineageIndex {
  /** Notification hook: `name` was registered (or overridden) with `pattern`. Called after every successful PathRegistry.set. */
  onSet(name: string, pattern: PathPattern): void;
  /** Notification hook: `name` (previously `pattern`) was removed. */
  onRemove(name: string, pattern: PathPattern): void;
  /** The entry whose pattern equals `pattern`, if registered. */
  selfEntry(pattern: PathPattern): string | undefined;
  /** Entries whose pattern is a proper prefix of `pattern`, nearest first. */
  ancestors(pattern: PathPattern): string[];
  /** Entries whose pattern is a proper extension of `pattern`, nearest first. */
  descendants(pattern: PathPattern): string[];
  /** The immediate parent entry, if any. */
  parent(pattern: PathPattern): string | undefined;
  /** Immediate children entries, sorted by canonical path. */
  children(pattern: PathPattern): string[];
  /** Entries sharing the same parent as `pattern` (excluding itself). */
  relatives(pattern: PathPattern): string[];
  /** Entries related to `pattern` per `config`, nearest first. */
  find(pattern: PathPattern, config: FindConfig): string[];
  /** All entries whose pattern matches the concrete `path`, best score first (stable: registration order breaks ties). */
  matching(path: RecursiveDescentSegments): MatchHit[];
  /** The tree structure of the currently registered patterns (DFS snapshot, children sorted by edge). */
  tree(): LineageNode;
  /** The single linear vec: all entry names in DFS pre-order. */
  linear(): string[];
}

/**
 * Kind-aware score of `pattern` against a concrete `path`. A pattern WITHOUT
 * recursive descent must prefix-match the concrete path segment by segment; a
 * pattern WITH recursive descent matches when its flattened selectors appear
 * as a SUBSEQUENCE of the concrete path. Returns the score fields, or
 * undefined on mismatch.
 */
export function scorePattern(pattern: PathPattern, path: RecursiveDescentSegments): ScoreFields | undefined {
  const patternSegments = pattern.flat();
  const concrete = flatten(path);
  const descents = Math.max(0, pattern.segments.groups.length - 1);
  if (descents > 0) {
    // descent pattern: subsequence match, tier 2 (clan, not direct lineage)
    let rest = concrete[Symbol.iterator]();
    let literals = 0;
    let wildcards = 0;
    for (const patternSegment of patternSegments) {
      let found = false;
      for (const concreteSegment of rest) {
        const hit = patternSegment.selector.kind === "Root" && concreteSegment.selector.kind === "Root" ? true : selectorMatches(patternSegment.selector, concreteSegment.selector);
        if (hit) {
          if (patternSegment.selector.kind === "Root" || patternSegment.selector.kind === "Key" || patternSegment.selector.kind === "Index") {
            literals += 1;
          } else {
            wildcards += 1;
          }
          found = true;
          break;
        }
      }
      if (!found) return undefined;
    }
    return { tier: 2, literals, wildcards, patternLen: patternSegments.length };
  }
  if (patternSegments.length > concrete.length) return undefined;
  let literals = 0;
  let wildcards = 0;
  for (let i = 0; i < patternSegments.length; i++) {
    const patternSegment = patternSegments[i]!;
    const concreteSegment = concrete[i]!;
    const ps = patternSegment.selector;
    const cs = concreteSegment.selector;
    if (ps.kind === "Root" && cs.kind === "Root") {
      literals += 1;
    } else if (ps.kind === "Key" && cs.kind === "Key" && ps.key === cs.key) {
      literals += 1;
    } else if (ps.kind === "Index" && cs.kind === "Index" && ps.index === cs.index) {
      literals += 1;
    } else if (ps.kind === "Wildcard" && (cs.kind === "Key" || cs.kind === "Index")) {
      wildcards += 1;
    } else if (ps.kind === "Union") {
      if (ps.members.some((member) => selectorMatches(member.selector, cs))) {
        wildcards += 1;
      } else {
        return undefined;
      }
    } else if (ps.kind === "Slice" && cs.kind === "Index" && sliceContains(ps.slice, cs.index)) {
      wildcards += 1;
    } else {
      return undefined;
    }
  }
  // tier: root-level patterns (`$`, `$[*]`, `$.*`) match every path, so they
  // are the LEAST specific and rank last; wildcard/slice/union patterns are
  // the cousin tier; everything else is exact (direct family)
  const tier = patternSegments.length <= 2 && patternSegments.every((s) => s.selector.kind === "Root" || s.selector.kind === "Wildcard") ? 3 : wildcards > 0 ? 1 : 0;
  return { tier, literals, wildcards, patternLen: patternSegments.length };
}

/** Does a single selector match a concrete selector (kind-aware)? */
export function selectorMatches(selector: PathSelector, concrete: PathSelector): boolean {
  if (selector.kind === "Key" && concrete.kind === "Key") return selector.key === concrete.key;
  if (selector.kind === "Index" && concrete.kind === "Index") return selector.index === concrete.index;
  if (selector.kind === "Wildcard" && (concrete.kind === "Key" || concrete.kind === "Index")) return true;
  if (selector.kind === "Slice" && concrete.kind === "Index") {
    return sliceContains(selector.slice, concrete.index);
  }
  if (selector.kind === "Union") {
    return selector.members.some((member) => selectorMatches(member.selector, concrete));
  }
  return false;
}

/** Coarse range check for scoring: `[start:end:step]` contains `index` within the start/end bounds (step ignored here — data-side resolution applies steps exactly). */
export function sliceContains(slice: SliceSelector, index: number): boolean {
  if (slice.start !== undefined && index < slice.start) return false;
  if (slice.end !== undefined && index >= slice.end) return false;
  return true;
}
