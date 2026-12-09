# dyn-rt-jsonpath

JSONPath parsing and path registries with lineage scoring.

Features:

- parse a JSONPath string into a deconstructed AST (`RecursiveDescentSegments`)
  and render it back canonically (`Display`) — keys, indexes (incl.
  negative), slices, unions, wildcards, recursive descent; filter selectors
  intentionally unsupported
- the `PathRegistry` port: a named, insertion-ordered store of canonical path
  patterns, with a `LineageIndex` attached (family tree + score matching)
- default adapters: `RegexPathTokenizer` (named-regex tokenizer, the only place
  `regex` is imported), `JsonPathRegistry` + `TrieLineageIndex`

Use cases:

- canonical path patterns as stable keys/names (e.g. reference targets in the
  jupyter runtime) — alias spellings like `$["store"].book` collide with
  `$.store.book`, so registration canonicalizes
- score-matching a concrete path against registered patterns, best first
  (exact literals > wildcards > recursive descent > root-level)
- lineage queries (nearest-first walk up/down the family tree)

## Contents

- **domain**
  - [`src/domain/parse.rs`](#srcdomainparse-rs) — the AST + `PathTokenizer` port
  - [`src/domain/registry.rs`](#srcdomainregistry-rs) — `PathRegistry` port + pattern vocabulary
  - [`src/domain/lineage.rs`](#srcdomainlineage-rs) — `LineageIndex` port + scoring
- **adapters**
  - [`src/adapters/regex_tokenizer.rs`](#srcadaptersregex_tokenizer-rs) — `RegexPathTokenizer`
  - [`src/adapters/lineage_trie.rs`](#srcadapterslineage_trie-rs) — `TrieLineageIndex`
  - [`src/adapters/jsonpath_registry.rs`](#srcadaptersjsonpath_registry-rs) — `JsonPathRegistry`
- **application**
  - [`src/application/parse.rs`](#srcapplicationparse-rs) — `parse_path`, `extract_segment`
  - [`src/application/registry.rs`](#srcapplicationregistry-rs) — `register_path`
- **crate root**
  - [`src/macros.rs`](#srcmacros-rs) — case-data constructor macros

## `src/domain/parse.rs`

The JSONPath AST and the tokenizer port. Nothing here imports `regex` —
tokenizing is a port; the regex adapter lives in `src/adapters/`.

### `JsonPath`, `RecursiveDescentSegments`, `RecursiveDescentSegment`, `PathSegment`

What they represent: a parsed path — root + a list of descent segments, each a
list of `PathSegment { access_strategy, selector }`. Purpose: the deconstructed
form every consumer matches against.

#### example(s)

```rust
use dyn_rt_jsonpath::{parse_path, RegexPathTokenizer, PathSelector, RecursiveDescentSegments};

let segments: RecursiveDescentSegments =
    parse_path(&RegexPathTokenizer, "$.store.book[0].title");
assert_eq!(segments.to_string(), "$.store.book[0].title"); // Display round-trips
// union with negative index, slice, recursive descent + wildcard:
assert_eq!(parse_path(&RegexPathTokenizer, "$[0,-1]").to_string(), "$[0,-1]");
assert_eq!(parse_path(&RegexPathTokenizer, "$.a[1:8:2]").to_string(), "$.a[1:8:2]");
assert_eq!(parse_path(&RegexPathTokenizer, "$..City[*]").to_string(), "$..City.*");
```

### `AccessStrategy` / `PathSelector` / `SliceSelector`

What they represent: per-segment access hint (`Mixed`/`Named`/`Positional`)
and the selector enum — `Root`, `Wildcard`, `Key(String)`, `Index(isize)`,
`Slice(SliceSelector)`, `Union(Vec<PathSegment>)`, `Unrecognized`.

#### example(s)

```rust
use dyn_rt_jsonpath::{parse_path, RegexPathTokenizer, PathSelector};

let segs = parse_path(&RegexPathTokenizer, "$.store.book[0].title");
let flat: Vec<&PathSelector> = segs.0[0].0.iter().map(|s| &s.selector).collect();
assert_eq!(
    flat,
    [
        &PathSelector::Root,
        &PathSelector::Key("store".into()),
        &PathSelector::Key("book".into()),
        &PathSelector::Index(0),
        &PathSelector::Key("title".into()),
    ]
);
```

### `PathTokenizer` (port)

What it is: the tokenizing port — splits a path string into segment tokens.
Purpose: swap tokenizers without touching the parser. Default impl:
`RegexPathTokenizer`.

#### usage

Implement `PathTokenizer` for a custom splitter and pass it to
`application::parse_path`.

## `src/domain/registry.rs`

The registry port and its vocabulary.

### `PathRegistry<V>` (port)

What it is: a named, insertion-ordered store of canonical path patterns
(`PathEntry<V>`), each a `PathPattern` wrapping parsed segments, with the
lineage index attached. Purpose: register patterns under names and query them
by lineage/matching.

#### usage

Default adapter `JsonPathRegistry`; register via `application::register_path`
with a `SetMode` (`FailIfExists` / `Overwrite` / …).

#### example(s)

```rust
use dyn_rt_jsonpath::{
    JsonPathRegistry, PathRegistry, RegexPathTokenizer, SetMode, register_path,
};

let mut registry = JsonPathRegistry::new();
register_path(
    &RegexPathTokenizer,
    &mut registry,
    "book",
    "$.store.book",
    (),
    SetMode::FailIfExists,
)
.unwrap();
register_path(
    &RegexPathTokenizer,
    &mut registry,
    "price",
    "$.store.book[*].price",
    (),
    SetMode::FailIfExists,
)
.unwrap();
assert_eq!(registry.len(), 2);
assert_eq!(registry.get("book").unwrap().pattern.canonical, "$.store.book");
```

### `PathPattern`, `PathEntry<V>`, `SetMode`, `PathRegistryError`

What they represent: a canonical parsed pattern (`PathPattern::new` validates
and canonicalizes), a named entry with a value, the registration collision
mode, and the error enum (`DuplicateName`, invalid patterns, …).

## `src/domain/lineage.rs`

The lineage index port: a family tree over registered patterns plus score
matching of a concrete path against them.

### `LineageIndex` (port) + `Direction`, `FindConfig`, `LineageNode`, `ScoreFields`, `MatchHit`

What they are: the port with mutation hooks (`insert`/`remove`…) and the
query vocabulary — walk `Direction::Up`/`Down`, `FindConfig`
(`include_self`, `max_depth`), hits with `ScoreFields`. Purpose: "which
registered patterns apply to this concrete path, best first" and nearest-first
lineage walks.

#### example(s)

```rust
use dyn_rt_jsonpath::{
    Direction, FindConfig, JsonPathRegistry, PathPattern, PathRegistry, RegexPathTokenizer,
    SetMode, parse_path, register_path,
};

let mut registry = JsonPathRegistry::new();
register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "price", "$.store.book[*].price", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "rootwild", "$[*]", (), SetMode::FailIfExists).unwrap();

// score matching against a concrete path, best first:
// exact literals (direct family) > wildcards (cousins) > recursive descent (clan) > root-level
let hits = registry.lineage().matching(&parse_path(&RegexPathTokenizer, "$.store.book[0].price"));
assert_eq!(hits[0].name, "book");
assert_eq!(hits[1].name, "price");
assert_eq!(hits[2].name, "rootwild"); // root-level `$[*]` is least specific, NOT a default

// lineage queries answer nearest-first (parent before grandparent, …)
let price = PathPattern::new(parse_path(&RegexPathTokenizer, "$.store.book[*].price")).unwrap();
let up = registry.lineage().find(&price, &FindConfig::new(Direction::Up).include_self(false));
assert_eq!(up[0], "book");
```

### `score_pattern` / `selector_matches`

What they are: the pure scoring/matching functions behind the index —
`score_pattern(pattern, concrete)` produces `ScoreFields`;
`selector_matches(pattern_selector, concrete_selector)` checks one selector.

## `src/adapters/regex_tokenizer.rs`

### `RegexPathTokenizer`

What it is: the default `PathTokenizer`, built from named single-purpose
regexes in an explicit ordered sequence (ADR 0005); the only file importing
`regex`.

#### example(s)

```rust
use dyn_rt_jsonpath::{PathTokenizer, RegexPathTokenizer, parse_path};

let tokenizer = RegexPathTokenizer;
let segments = parse_path(&tokenizer, "$.a.b[2]");
assert_eq!(segments.to_string(), "$.a.b[2]");
```

## `src/adapters/lineage_trie.rs`

### `TrieLineageIndex`

What it is: the default `LineageIndex` — a segment trie with a recursive-descent
index, wired into `JsonPathRegistry` through the index hooks. Purpose: fast
family/score queries over the registered patterns.

## `src/adapters/jsonpath_registry.rs`

### `JsonPathRegistry<V, L>`

What it is: the default `PathRegistry` — an entries vec plus a lineage index
(`TrieLineageIndex` by default), with `with_index` to supply a custom `L`.
Purpose: the ready-to-use registry; implement `PathRegistry` directly only if
you need a merged single-structure store.

## `src/application/parse.rs`

### `parse_path` / `extract_segment`

What they are: the parse use cases — `parse_path(&tokenizer, "$.a[0]")` into the
AST, `extract_segment(&tokenizer, token)` for one segment token.

#### example(s)

```rust
use dyn_rt_jsonpath::{extract_segment, parse_path, RegexPathTokenizer, PathSelector};

let ast = parse_path(&RegexPathTokenizer, "$.a[0]");
assert_eq!(ast.to_string(), "$.a[0]");
let seg = extract_segment(&RegexPathTokenizer, "0"); // a bare selector token
assert_eq!(seg.selector, PathSelector::Index(0));
```

## `src/application/registry.rs`

### `register_path`

What it is: the registration use case — parses + canonicalizes the pattern,
then inserts into the registry under `name` with the given `SetMode` and value.

#### example(s)

See the `PathRegistry` example under [`src/domain/registry.rs`](#srcdomainregistry-rs).

## `src/macros.rs`

Case-data constructor macros for the test suites (ADR 0004): e.g.
`json_path_key_selector_segment!`, `json_path_index_selector_segment!`,
`json_path_slice_selector_segment!`, `json_path_union_selector_segment!`,
`json_path_wildcard_segment!`, `new_recursive_descent_segment(s)!`. Test-support
only — no runtime example.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
