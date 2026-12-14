# @dyn-rt/uri-matcher

A general-purpose **URI pattern matching engine** over the RFC 3986 trees of
`@dyn-rt/uri` — zenoh-style key expressions extended with `{a,b}` XOR
alternation. It knows nothing about kernels, markdown, or dyn-rt: it is a pure
pattern-string → pattern-tree → match engine, so any module can bind patterns
to its own registries. Port of `libs/rust/uri-matcher`.

Features:

- pattern grammar: `scheme://authority-chunk/seg/seg…?query#frag`
  (hierarchical) or `scheme:opaque-chunk` (e.g. `mailto:*@gmail.com`)
- `*` inside a chunk = any substring (crosses `/` in opaque chunks); `*` as a
  whole path segment = exactly one segment; `**` = zero or more segments (an
  exact `**` authority also swallows the path, so `dynrt://**` = any
  hierarchical `dynrt:` URI); `{a,b}` = XOR alternation
- `?query` / `#frag` in a pattern match **exactly when present**, wildcard when
  absent — a pattern with only scheme+authority+path accepts ANY query/fragment
- matching is structural against the parsed `Uri` tree (chunks compile to
  anchored regexes; segments match recursively), never a regex over the raw URI
  string
- canonical `toPatternString()` re-render
- conformance: the shared `libs/testdata/uri-matcher/patterns.json` table (29
  cases: canonical renders, matches/rejects, typed error kinds) is run by the
  test suite

Use cases:

- kernelspec declarations in the jupyter runtime: a kernel registers
  `uriPatterns` (matched here) + `formats`, and the md-uri-router-kernel
  routes a cell's first un-stamped directive by them
- any topic/address router over URIs (zenoh-style)

## Contents

- [@dyn-rt/uri-matcher](#dyn-rt-uri-matcher)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/error.ts`](#srcerrorts)
  - [`src/index.ts`](#srcindexts)

## `src/domain.ts`

The pattern tree and grammar (ADR 0005: named `RE_*` RegExp constants applied
in an explicit ordered sequence).

### `UriPattern`, `SchemePattern`, `ChunkPattern` / `ChunkPart`, `SegmentPattern`

What they represent: the parsed pattern — scheme (`{ kind: "Lit"; value }` /
`{ kind: "Any" }`), an authority chunk + path segments (hierarchical) or one
opaque chunk, plus optional exact `query` / `fragment`. `ChunkPart` is
`{ kind: "Lit"; value }` / `{ kind: "Star" }` / `{ kind: "Alt"; alts }`;
`SegmentPattern` is `{ kind: "Chunk"; chunk }` / `{ kind: "AnyOne" }` (`*`) /
`{ kind: "AnyRest" }` (`**`). `toPatternString()` re-renders canonically;
`chunkRegex()` compiles a chunk to an anchored `RegExp` for matching.

#### example(s)

```ts
import { parsePattern, toPatternString } from "@dyn-rt/uri-matcher";

const p = parsePattern("dynrt://{md,fn}-kernel/{config, invoke}?op=run");
// whitespace inside {a,b} normalizes in the canonical render
toPatternString(p); // "dynrt://{md,fn}-kernel/{config,invoke}?op=run"
```

## `src/application.ts`

The primary functions.

### `parsePattern`

What: `parsePattern(input) -> UriPattern` — pattern string → validated tree
(literal runs validated per component with the `@dyn-rt/uri` grammar
validators); throws `UriPatternError` on failure.

### `matches` / `matchesStr` / `authorityString`

What: structural match of a parsed `Uri` against a pattern
(`matches(pattern, uri)`), or parse+match in one call
(`matchesStr(patternStr, uri)`); `authorityString(authority)` renders the
authority for chunk matching.

#### example(s)

```ts
import { parse } from "@dyn-rt/uri";
import type { Uri } from "@dyn-rt/uri";
import { matches, matchesStr, parsePattern } from "@dyn-rt/uri-matcher";

function uri(input: string): Uri {
  const r = parse(input);
  if (!("Absolute" in r)) throw new Error("absolute");
  return r.Absolute;
}

const config = parsePattern("dynrt://md-uri-router-kernel/config");
matches(config, uri("dynrt://md-uri-router-kernel/config")); // true
// absent ?query/#fragment in the pattern are wildcards:
matches(config, uri("dynrt://md-uri-router-kernel/config?op=run#x")); // true
matches(config, uri("dynrt://md-uri-router-kernel/invoke")); // false

// wildcards, XOR, opaque schemes:
matchesStr("dynrt://h/*", uri("dynrt://h/config")); // true
matchesStr("dynrt://h/*", uri("dynrt://h")); // false — * = exactly one segment
matchesStr("dynrt://h/**", uri("dynrt://h/a/b")); // true — ** = zero or more
matchesStr("dynrt://**", uri("dynrt://any.host/a/b")); // true — ** authority swallows path
matchesStr("dynrt://h/{config,invoke}", uri("dynrt://h/invoke")); // true
matchesStr("mailto:*@gmail.com", uri("mailto:alice@gmail.com")); // true
matchesStr("mailto:*@gmail.com", uri("mailto:alice@yahoo.com")); // false
// ?query in the pattern matches exactly when present:
matchesStr("dynrt://h/c?op=run", uri("dynrt://h/c?op=run")); // true
matchesStr("dynrt://h/c?op=run", uri("dynrt://h/c?op=stop")); // false
```

## `src/error.ts`

`UriPatternError` — the module's closed error vocabulary (Rust's
`#[non_exhaustive]` enum → a class with a `kind` discriminant). Kinds, with
when each occurs:

- `InvalidScheme` — the scheme part is neither a valid scheme nor `*`
- `InvalidChunk` — a chunk's literal run failed the component's charset, or an
  empty `{}` alternation (carries `component` + `value`)
- `InvalidSegment` — a segment pattern is malformed (e.g. `**` embedded in a
  segment)
- `InvalidQueryOrFragment` — the pattern's `?query` / `#fragment` is invalid
- `Adapter` — an adapter-level failure

#### example(s)

```ts
import { UriPatternError, parsePattern } from "@dyn-rt/uri-matcher";

try {
  parsePattern("1bad://x");
} catch (err) {
  (err as UriPatternError).kind; // "InvalidScheme"
}

try {
  parsePattern("dynrt://h/a**b");
} catch (err) {
  (err as UriPatternError).kind; // "InvalidSegment"
}
```

## `src/index.ts`

The public surface: re-exports of `domain.ts`, `application.ts`, and
`error.ts`. JSON (de)serialization of pattern trees is native (`JSON.stringify`).

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
