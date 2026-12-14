//! The URI pattern tree and grammar (zenoh-style key expressions over RFC 3986
//! URIs, plus `{a,b}` XOR alternation), port of
//! libs/rust/uri-matcher/src/domain.rs:
//!
//! ```text
//! pattern = scheme ":" rest [ "?" query ] [ "#" fragment ]
//! scheme  = literal-scheme / "*"
//! rest    = "//" authority-chunk [ "/" path ]   (hierarchical)
//!         / opaque-chunk                          (no "//", e.g. mailto:*@gmail.com)
//!         / ""                                    (empty rest)
//! chunk   = literal* with "*" (any substring; crosses "/" in opaque chunks)
//!           and "{a,b}" (XOR alternation of literals)
//! path    = segment ( "/" segment )*  — segment = chunk / "*" / "**"
//! "*" as a full path segment matches exactly one segment; "**" matches zero
//! or more segments. An exact "**" as the AUTHORITY chunk additionally
//! swallows the whole path (`dynrt://**` = any hierarchical dynrt URI).
//! ?query / #frag match exactly when present, else wildcard.
//! ```
//!
//! Matching is structural, against the parsed @dyn-rt/uri tree.
//!
//! TS adaptation: Rust enums become discriminated unions (`kind` tag), Rust
//! structs become interfaces, `Option<T>` fields are `T | undefined`, and the
//! Rust named `Regex` constants become named `RegExp` constants (ADR 0005).
//! `regex::escape` becomes an escape of the JS regex syntax characters.

import { UriPatternError } from "./error.ts";

// --- named pattern-splitting regexes (ADR 0005) --------------------------------

/** The scheme prefix of a pattern, literal or `*`: `^(scheme|\*):`. */
const RE_PATTERN_SCHEME = /^([A-Za-z][A-Za-z0-9+.\-]*|\*):/;

/** The "//" introducing a hierarchical pattern's authority. */
const RE_PATTERN_AUTHORITY_PREFIX = /^\/\//;

/** Locates the first "/" separating authority from path. */
const RE_PATTERN_AUTHORITY_SPLIT = /\//;

/** Splits the path into segment patterns on "/". */
const RE_PATTERN_PATH_SPLIT = /\//;

/** Splits off the pattern's query at the first "?". */
const RE_PATTERN_QUERY_SPLIT = /\?/;

/** Splits off the pattern's fragment at the first "#". */
const RE_PATTERN_FRAGMENT_SPLIT = /#/;

/** A `{a,b}` alternation inside a chunk. */
const RE_CHUNK_ALT = /\{([^{}]*)\}/g;

/** A `*` wildcard inside a chunk. */
const RE_CHUNK_STAR = /\*/g;

/** Escapes a literal for embedding in a RegExp body (port of `regex::escape`). */
const RE_REGEX_META = /[.*+?^${}()|[\]\\]/g;

function escapeRegExp(literal: string): string {
  return literal.replace(RE_REGEX_META, "\\$&");
}

// --- the pattern tree -----------------------------------------------------------

/** The scheme part of a pattern. */
export type SchemePattern = { kind: "Lit"; value: string } | { kind: "Any" };

/** One part of a chunk pattern. */
export type ChunkPart = { kind: "Lit"; value: string } | { kind: "Star" } | { kind: "Alt"; alts: string[] };

/** A chunk pattern: authority, opaque part, or a single path segment. */
export interface ChunkPattern {
  parts: ChunkPart[];
}

/** One path segment pattern. */
export type SegmentPattern = { kind: "Chunk"; chunk: ChunkPattern } | { kind: "AnyOne" } | { kind: "AnyRest" };

/** A parsed URI pattern. */
export interface UriPattern {
  scheme: SchemePattern;
  /** Hierarchical patterns (`//…`) carry an authority chunk + path segments. */
  authority: ChunkPattern | undefined;
  path: SegmentPattern[];
  /** Opaque patterns (no `//`) carry one opaque chunk instead. */
  opaque: ChunkPattern | undefined;
  /** Exact-match query when present; absent = wildcard. */
  query: string | undefined;
  /** Exact-match fragment when present; absent = wildcard. */
  fragment: string | undefined;
}

/** Whether this chunk is exactly `**` (two stars, no literals/alts). Port of `ChunkPattern::is_star_star`. */
export function isStarStar(chunk: ChunkPattern): boolean {
  return chunk.parts.length === 2 && chunk.parts.every((part) => part.kind === "Star");
}

/** Renders a chunk pattern back to its pattern-string form (port of `ChunkPattern::to_chunk_string`). */
function chunkToString(chunk: ChunkPattern): string {
  return chunk.parts
    .map((part) => {
      if (part.kind === "Lit") {
        return part.value;
      }
      if (part.kind === "Star") {
        return "*";
      }
      return `{${part.alts.join(",")}}`;
    })
    .join("");
}

/** Renders one segment pattern (port of `SegmentPattern::to_segment_string`). */
function segmentToString(segment: SegmentPattern): string {
  if (segment.kind === "Chunk") {
    return chunkToString(segment.chunk);
  }
  return segment.kind === "AnyOne" ? "*" : "**";
}

/** Canonical re-render of the pattern string. Port of `UriPattern::to_pattern_string`. */
export function toPatternString(pattern: UriPattern): string {
  let out = pattern.scheme.kind === "Lit" ? `${pattern.scheme.value}:` : "*:";
  if (pattern.authority !== undefined) {
    out += "//";
    out += chunkToString(pattern.authority);
  }
  if (pattern.opaque !== undefined) {
    out += chunkToString(pattern.opaque);
  }
  // an exact `**` authority carries an implicit any-rest path segment
  // (added by the parser); don't render it as a second `/**`
  const implicitAnyRest = pattern.authority !== undefined && isStarStar(pattern.authority) && pattern.path[0]?.kind === "AnyRest";
  pattern.path.forEach((segment, index) => {
    if (implicitAnyRest && index === 0) {
      return;
    }
    out += "/";
    out += segmentToString(segment);
  });
  if (pattern.query !== undefined) {
    out += "?";
    out += pattern.query;
  }
  if (pattern.fragment !== undefined) {
    out += "#";
    out += pattern.fragment;
  }
  return out;
}

// --- chunk parsing (named regexes, explicit ordered steps) -----------------------

/**
 * Parses a chunk (authority / opaque / one segment) into parts: `{a,b}` alts
 * first, then `*` stars, literals in between. Throws `UriPatternError` on an
 * invalid literal run or an empty / star-bearing alternation.
 */
export function parseChunk(component: string, raw: string, valid: (lit: string) => boolean): ChunkPattern {
  // collect alt and star spans, in order
  const spans: [number, number, ChunkPart][] = [];
  for (const cap of raw.matchAll(RE_CHUNK_ALT)) {
    const inner = cap[1] ?? "";
    const alts = inner
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    if (alts.length === 0 || inner.includes("*")) {
      throw new UriPatternError("InvalidChunk", { component, value: raw });
    }
    for (const alt of alts) {
      if (!valid(alt)) {
        throw new UriPatternError("InvalidChunk", { component, value: raw });
      }
    }
    spans.push([cap.index, cap.index + cap[0].length, { kind: "Alt", alts }]);
  }
  for (const m of raw.matchAll(RE_CHUNK_STAR)) {
    // a '*' inside an alternation was already rejected above; bare stars:
    if (!spans.some(([s, e]) => s <= m.index && m.index < e)) {
      spans.push([m.index, m.index + 1, { kind: "Star" }]);
    }
  }
  spans.sort((a, b) => a[0] - b[0]);
  // literal runs between spans must be valid for the component
  const parts: ChunkPart[] = [];
  let pos = 0;
  for (const [start, end, part] of spans) {
    if (start > pos) {
      const lit = raw.slice(pos, start);
      if (!valid(lit)) {
        throw new UriPatternError("InvalidChunk", { component, value: raw });
      }
      parts.push({ kind: "Lit", value: lit });
    }
    parts.push(part);
    pos = end;
  }
  if (pos < raw.length) {
    const lit = raw.slice(pos);
    if (!valid(lit)) {
      throw new UriPatternError("InvalidChunk", { component, value: raw });
    }
    parts.push({ kind: "Lit", value: lit });
  }
  return { parts };
}

/**
 * Compiles a chunk pattern to an anchored regex (literals escaped, `*` → `.*`,
 * `{a,b}` → `(?:a|b)`). Port of `chunk_regex`.
 */
export function chunkRegex(chunk: ChunkPattern): RegExp {
  let body = "";
  for (const part of chunk.parts) {
    if (part.kind === "Lit") {
      body += escapeRegExp(part.value);
    } else if (part.kind === "Star") {
      body += ".*";
    } else {
      body += `(?:${part.alts.map(escapeRegExp).join("|")})`;
    }
  }
  return new RegExp(`^${body}$`);
}

/** The length of the scheme prefix (`scheme:` incl. the ':') if `input` starts with one. */
export function patternSchemePrefix(input: string): number | undefined {
  const cap = RE_PATTERN_SCHEME.exec(input);
  return cap === null ? undefined : cap[0].length;
}

/** Whether `input` starts with the "//" authority prefix. */
export function patternStartsWithAuthority(input: string): boolean {
  return RE_PATTERN_AUTHORITY_PREFIX.test(input);
}

/** Splits authority from path at the first "/" (the "/" stays on the path). */
export function splitPatternAuthority(input: string): [string, string] {
  const m = RE_PATTERN_AUTHORITY_SPLIT.exec(input);
  if (m === null) {
    return [input, ""];
  }
  return [input.slice(0, m.index), input.slice(m.index)];
}

/** Splits the path into segment patterns on "/". */
export function splitPatternPath(path: string): string[] {
  return path.split(RE_PATTERN_PATH_SPLIT);
}

/** Splits off the pattern's query at the first "?" (splitn 2). */
export function splitPatternQuery(input: string): [string, string | undefined] {
  const m = RE_PATTERN_QUERY_SPLIT.exec(input);
  if (m === null) {
    return [input, undefined];
  }
  return [input.slice(0, m.index), input.slice(m.index + 1)];
}

/** Splits off the pattern's fragment at the first "#" (splitn 2). */
export function splitPatternFragment(input: string): [string, string | undefined] {
  const m = RE_PATTERN_FRAGMENT_SPLIT.exec(input);
  if (m === null) {
    return [input, undefined];
  }
  return [input.slice(0, m.index), input.slice(m.index + 1)];
}
