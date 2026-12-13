# @dyn-rt/jsonpath

The JSONPath module (ADR 0010): parse a JSONPath string into its deconstructed
AST, render it back canonically, and register canonical path patterns in an
ordered `PathRegistry` with a lineage index (family tree + score matching) for
pattern lookups. Port of `libs/rust/jsonpath`. Hexagon inside (ADR 0007):
domain (pure), application (parse/register use cases), adapters (the only place
regex is used + the default registry/index implementations).

Features:

- `domain/parse.ts` — the AST as plain data (discriminated unions): `RecursiveDescentSegments` → `RecursiveDescentSegment` → `PathSegment` (`AccessStrategy` × `PathSelector`: Root/Wildcard/Key/Index/Slice/Union), canonical rendering (`renderSegments` — go's `String()` join rules), constructor helpers (`rootSegment()`, `keySegment("a")`, …, the ports of the Rust `json_path_*_segment!` macros), and the `PathTokenizer` port
- `domain/registry.ts` — `PathPattern` (canonical compiled pattern, rejects non-root/unrecognized/filter paths), `PathEntry`, `SetMode`, the `PathRegistry<V>` port, `PathRegistryError`
- `domain/lineage.ts` — the `LineageIndex` port (self/ancestors/descendants/parent/children/relatives/find/matching/tree/linear), `FindConfig`, `Direction`, `ScoreFields` + `scoreCmp`, `scorePattern`, `selectorMatches`
- `application/parse.ts` — `parsePath` (4 explicit steps over the tokenizer), `extractSegment`, `extractUnionSegment`
- `application/registry.ts` — `registerPath` (parse + canonicalize + set)
- `adapters/regex_tokenizer.ts` — `RegexPathTokenizer`: named single-purpose regexes applied in the explicit step order (the only regex in the crate)
- `adapters/lineage_trie.ts` — `TrieLineageIndex`: segment trie (sentinel edge at `..` boundaries) + descent subsequence index
- `adapters/jsonpath_registry.ts` — `JsonPathRegistry<V>`: ordered entries + lineage index wired through `onSet`/`onRemove`

Use cases:

- parsing/resolving JSONPath expressions against reflected trees (manipulation's `DynObject` is built on the AST)
- named pattern registries with canonicalization (`$['a']['b']` ≡ `$.a.b`), duplicate detection, and lineage queries ("what patterns are near this path?")
- the key-router kernel's `jsonpath` lookup processor (patterns → canonical keys via `JsonPathRegistry`)

## Contents

- [@dyn-rt/jsonpath](#dyn-rt-jsonpath)
  - [Contents](#contents)
  - [`src/domain/parse.ts`](#srcdomainparsets)
  - [`src/domain/registry.ts`](#srcdomainregistryts)
  - [`src/domain/lineage.ts`](#srcdomainlineagets)
  - [`src/application/`](#srcapplication)
  - [`src/adapters/`](#srcadapters)
  - [`src/index.ts`](#srcindexts)

## `src/domain/parse.ts`

The JSONPath AST + rendering + the `PathTokenizer` port. Plain data, so ASTs
JSON-compare structurally in tests.

### Example

```ts
import { RegexPathTokenizer, parsePath, renderSegments, rootSegment, keySegment, indexSegment, descentSegment, descentSegments } from "@dyn-rt/jsonpath";

const ast = parsePath(new RegexPathTokenizer(), "$.store.book[0].title");
renderSegments(ast); // "$.store.book[0].title"

// AST shape is plain data:
const expected = descentSegments(descentSegment(rootSegment(), keySegment("store"), keySegment("book"), indexSegment(0), keySegment("title")));
JSON.stringify(ast) === JSON.stringify(expected); // true
```

## `src/domain/registry.ts`

`PathPattern.new(segments)` validates (must start at `$`, no `Unrecognized`,
no `[?(...)]` filters) and canonicalizes via rendering; `PathRegistry<V>` is the
port (`set`/`get`/`findCanonical`/`remove`/`iter`/`names`/`lineage`), `SetMode`
controls duplicate handling, errors are thrown as `PathRegistryError`.

### Example

```ts
import { JsonPathRegistry, PathPattern, RegexPathTokenizer, SetMode, parsePath } from "@dyn-rt/jsonpath";

const registry = new JsonPathRegistry<number>();
const pattern = PathPattern.new(parsePath(new RegexPathTokenizer(), "$['a']['b']"));
registry.set("byName", pattern, 1, SetMode.FailIfExists);
registry.findCanonical("$.a.b")?.name; // "byName" — canonical form resolves
registry.names(); // ["byName"]
```

## `src/domain/lineage.ts`

The `LineageIndex` port + scoring: `scorePattern` prefix-matches (or
subsequence-matches for `..` patterns) a registered pattern against a concrete
path and returns `ScoreFields` (tier 0 exact < 1 wildcard < 2 descent < 3
root-level, then more literals / fewer wildcards / longer pattern —
`scoreCmp` orders best-first).

### Example

```ts
import { PathPattern, RegexPathTokenizer, parsePath, scorePattern } from "@dyn-rt/jsonpath";

const tokenizer = new RegexPathTokenizer();
const path = parsePath(tokenizer, "$.store.book[0].price");
scorePattern(PathPattern.new(parsePath(tokenizer, "$.store.book[*]")), path)?.tier; // 1 (wildcard)
scorePattern(PathPattern.new(parsePath(tokenizer, "$..price")), path)?.tier; // 2 (descent)
scorePattern(PathPattern.new(parsePath(tokenizer, "$.other")), path); // undefined (no match)
```

## `src/application/`

`parse.ts`: `parsePath(tokenizer, path)` — steps 1-4 (descent split, dot
split, bracket split, per-token `extractSegment`); `registry.ts`:
`registerPath(tokenizer, registry, name, path, value, mode)` throws
`PathRegistryError` at registration time on invalid paths.

## `src/adapters/`

`regex_tokenizer.ts` — `RegexPathTokenizer` (named regexes, one per pipeline
step; note JS regex needs `[^\]]` where Rust writes `[^]]`, and escape pairs
are `\\\\.`); `lineage_trie.ts` — `TrieLineageIndex` (trie + descent index,
DFS snapshots); `jsonpath_registry.ts` — `JsonPathRegistry<V>` (entries array

- index kept in sync via hooks; `JsonPathRegistry.new()` for the default trie).

### Example

```ts
import { JsonPathRegistry, RegexPathTokenizer, SetMode, parsePath, PathPattern } from "@dyn-rt/jsonpath";

const tokenizer = new RegexPathTokenizer();
const registry = JsonPathRegistry.new<string>();
const add = (name: string, path: string) => registry.set(name, PathPattern.new(parsePath(tokenizer, path)), name, SetMode.FailIfExists);
add("book", "$.store.book");
add("price", "$.store.book[0].price");
add("anyPrice", "$..price");

registry.lineage().ancestors(PathPattern.new(parsePath(tokenizer, "$.store.book[0].price")));
// ["book"] — nearest first
registry
  .lineage()
  .matching(parsePath(tokenizer, "$.store.book[0].price"))
  .map((h) => `${h.name}@${h.score.tier}`);
// ["price@0", "book@0", "anyPrice@2"]
```

## `src/index.ts`

Re-exports the domain and application flat, plus `adapters` as a namespace
and the three default adapters (`RegexPathTokenizer`, `TrieLineageIndex`,
`JsonPathRegistry`).

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
