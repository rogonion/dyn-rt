//! The pattern engine use cases, port of
//! libs/rust/uri-matcher/src/application.rs: `parsePattern` turns a pattern
//! string into the `UriPattern` tree (validating literal runs against the
//! RFC 3986 component validators from @dyn-rt/uri), and `matches` checks a
//! parsed `Uri` against it structurally. Rust `Result<T, UriPatternError>`
//! -> throw `UriPatternError`; functions are sync.

import type { Authority, Path, Uri } from "@dyn-rt/uri";
import { authorityToUriString, isAsciiAlphanumeric, isValidQueryOrFragment, isValidRegName, isValidScheme, isValidSegment, pathToUriString } from "@dyn-rt/uri";

import type { ChunkPattern, SchemePattern, SegmentPattern, UriPattern } from "./domain.ts";
import { chunkRegex, parseChunk, patternSchemePrefix, patternStartsWithAuthority, splitPatternAuthority, splitPatternFragment, splitPatternPath, splitPatternQuery } from "./domain.ts";
import { UriPatternError } from "./error.ts";

/**
 * Parses a URI pattern string (zenoh-style + `{a,b}` XOR):
 * `dynrt://md-router-kernel/config`, `mailto:*@gmail.com`, `dynrt://**`, …
 * Throws `UriPatternError` on the first grammar violation.
 */
export function parsePattern(input: string): UriPattern {
  const trimmed = input.trim();
  const prefixLen = patternSchemePrefix(trimmed);
  if (prefixLen === undefined) {
    throw new UriPatternError("InvalidScheme", { value: trimmed });
  }
  const schemeRaw = trimmed.slice(0, prefixLen - 1); // strip the ':'
  let scheme: SchemePattern;
  if (schemeRaw === "*") {
    scheme = { kind: "Any" };
  } else if (isValidScheme(schemeRaw)) {
    scheme = { kind: "Lit", value: schemeRaw };
  } else {
    throw new UriPatternError("InvalidScheme", { value: schemeRaw });
  }
  let rest = trimmed.slice(prefixLen);
  // fragment, then query (same order as URI parsing)
  const [restNoFragment, fragment] = splitPatternFragment(rest);
  if (fragment !== undefined && !isValidQueryOrFragment(fragment)) {
    throw new UriPatternError("InvalidQueryOrFragment", { value: fragment });
  }
  rest = restNoFragment;
  const [restNoQuery, query] = splitPatternQuery(rest);
  if (query !== undefined && !isValidQueryOrFragment(query)) {
    throw new UriPatternError("InvalidQueryOrFragment", { value: query });
  }
  rest = restNoQuery;

  if (patternStartsWithAuthority(rest)) {
    // hierarchical: //authority-chunk/path-segments
    const afterSlashes = rest.slice(2);
    const [authorityRaw, pathRaw] = splitPatternAuthority(afterSlashes);
    const authority = parseChunk("authority", authorityRaw, authorityChunkValid);
    const path: SegmentPattern[] = [];
    // an exact `**` authority chunk swallows authority AND path (zenoh
    // semantics: `**` matches any remaining chunks, so `dynrt://**` is
    // "any hierarchical dynrt URI" and `dynrt://**/config` ends in /config)
    if (authorityRaw === "**") {
      path.push({ kind: "AnyRest" });
    }
    if (pathRaw.length > 0) {
      for (const segmentRaw of splitPatternPath(pathRaw.slice(1))) {
        path.push(parseSegment(segmentRaw));
      }
    }
    return { scheme, authority, path, opaque: undefined, query, fragment };
  }
  // opaque (or empty rest): one chunk, matched against the rootless path
  const opaque = rest.length === 0 ? undefined : parseChunk("opaque", rest, isValidSegment);
  return { scheme, authority: undefined, path: [], opaque, query, fragment };
}

/** One path segment pattern: `**` → AnyRest, `*` → AnyOne, else a chunk. */
function parseSegment(raw: string): SegmentPattern {
  if (raw === "**") {
    return { kind: "AnyRest" };
  }
  if (raw === "*") {
    return { kind: "AnyOne" };
  }
  if (raw.includes("**")) {
    throw new UriPatternError("InvalidSegment", { value: raw });
  }
  return { kind: "Chunk", chunk: parseChunk("segment", raw, isValidSegment) };
}

/**
 * Authority chunk literals validate against the reg-name charset plus the
 * userinfo/port/IP-literal separator chars (`@ : [ ] %`).
 */
function authorityChunkValid(lit: string): boolean {
  return isValidRegName(lit) || [...lit].every((c) => isAsciiAlphanumeric(c) || "-._~!$&'()*+,;=@[]:%".includes(c));
}

/** The path's segments, whatever its grammar form (port of the `Path` match in `matches`). */
function pathSegments(path: Path): string[] {
  if (path === "Empty") {
    return [];
  }
  if ("Abempty" in path) {
    return path.Abempty;
  }
  if ("Absolute" in path) {
    return path.Absolute;
  }
  if ("Rootless" in path) {
    return path.Rootless;
  }
  return path.Noscheme;
}

/** Whether `pattern` matches the parsed absolute `uri` (structurally). */
export function matches(pattern: UriPattern, uri: Uri): boolean {
  // scheme
  if (pattern.scheme.kind === "Lit" && uri.scheme !== pattern.scheme.value) {
    return false;
  }
  // authority vs opaque form must line up
  if (pattern.authority !== undefined && pattern.opaque === undefined) {
    const authority = uri.authority;
    if (authority === null) {
      return false;
    }
    if (!chunkMatches(pattern.authority, authorityToUriString(authority))) {
      return false;
    }
    if (!matchSegments(pattern.path, pathSegments(uri.path))) {
      return false;
    }
  } else if (pattern.authority === undefined && pattern.opaque !== undefined) {
    if (uri.authority !== null) {
      return false;
    }
    // the opaque part is the rootless path's rendered text
    if (!chunkMatches(pattern.opaque, pathToUriString(uri.path))) {
      return false;
    }
  } else if (pattern.authority === undefined && pattern.opaque === undefined) {
    // empty rest: only the empty path, no authority
    if (uri.authority !== null || uri.path !== "Empty") {
      return false;
    }
  } else {
    return false; // unreachable by construction
  }
  // query / fragment: exact when present, wildcard when absent
  if (pattern.query !== undefined && uri.query !== pattern.query) {
    return false;
  }
  if (pattern.fragment !== undefined && uri.fragment !== pattern.fragment) {
    return false;
  }
  return true;
}

/** Chunk match: compile the chunk to an anchored regex and full-match. */
function chunkMatches(chunk: ChunkPattern, value: string): boolean {
  return chunkRegex(chunk).test(value);
}

/** Recursive segment matcher (`*` = one segment, `**` = zero or more). */
function matchSegments(pattern: SegmentPattern[], segments: string[]): boolean {
  const head = pattern[0];
  const rest = pattern.slice(1);
  if (head === undefined) {
    return segments.length === 0;
  }
  if (head.kind === "AnyRest") {
    // "**" matches zero or more segments: try every split point
    for (let skip = 0; skip <= segments.length; skip++) {
      if (matchSegments(rest, segments.slice(skip))) {
        return true;
      }
    }
    return false;
  }
  if (segments.length === 0) {
    return false;
  }
  if (head.kind === "AnyOne") {
    return matchSegments(rest, segments.slice(1));
  }
  return chunkMatches(head.chunk, segments[0]!) && matchSegments(rest, segments.slice(1));
}

/** Convenience: parse `patternStr` and match it against `uri` in one call. */
export function matchesStr(patternStr: string, uri: Uri): boolean {
  return matches(parsePattern(patternStr), uri);
}

/** Renders an authority for chunk matching (userinfo@host:port). */
export function authorityString(authority: Authority): string {
  return authorityToUriString(authority);
}
