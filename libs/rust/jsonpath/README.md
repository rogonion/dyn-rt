# dyn-rt-jsonpath

JSONPath parsing into a deconstructed AST (`RecursiveDescentSegments`) via named regexes (`RegexPathTokenizer` adapter), with `Display` rendering back to path text. Keys, indexes (incl. negative), slices, unions, wildcards, recursive descent. Filter selectors intentionally unsupported. Also home to the `PathRegistry` port — a named, insertion-ordered store of canonical path patterns with a `LineageIndex` attached (family tree + score matching; default adapters `ComposedPathRegistry` + `TrieLineageIndex`). Usable independently; facade: `dyn_rt::jsonpath`.

```rust
use dyn_rt::jsonpath;

let segments = path::parse("$.store.book[0].title");
assert_eq!(segments.to_string(), "$.store.book[0].title");
assert_eq!(path::parse("$[0,-1]").to_string(), "$[0,-1]");   // union, negative index
assert_eq!(path::parse("$.a[1:8:2]").to_string(), "$.a[1:8:2]"); // slice
assert_eq!(path::parse("$..City[*]").to_string(), "$..City.*"); // recursive descent
```

## Path registry (port) + lineage index

`PathRegistry` is a **port** (domain) — a named, insertion-ordered store of
canonical path patterns with a `LineageIndex` attached (family tree + score
matching, exposed via `registry.lineage()`). The default adapter is
`ComposedPathRegistry` (entries vec + `TrieLineageIndex` wired through the
index hooks); a merged single-structure adapter can implement the port
directly.

```rust
use dyn_rt::jsonpath::{self, ComposedPathRegistry, Direction, FindConfig, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = ComposedPathRegistry::new();

// register canonical patterns (alias spellings like $["store"].book collide with $.store.book)
register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "price", "$.store.book[*].price", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "rootwild", "$[*]", (), SetMode::FailIfExists).unwrap();

// score matching against a concrete path, best first:
// exact literals (direct family) > wildcards (cousins) > recursive descent (clan) > root-level (least specific)
let hits = registry.lineage().matching(&path::parse("$.store.book[0].price"));
assert_eq!(hits[0].name, "book");     // exact ancestor wins
assert_eq!(hits[1].name, "price");    // wildcard-involving pattern next
assert_eq!(hits[2].name, "rootwild"); // root-level `$[*]` last (it matches every path)
// note: a root-level pattern is NOT a "default" — it is just the least specific
// pattern. A default is whatever the consumer explicitly designates (e.g. a
// dedicated default slot), never inferred from `$`/`*`.

// lineage queries answer nearest-first (parent before grandparent, …)
let price = PathPattern::new(path::parse("$.store.book[*].price")).unwrap();
let up = registry.lineage().find(&price, &FindConfig::new(Direction::Up).include_self(false));
assert_eq!(up[0], "book");
```

Full examples: <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/jsonpath.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
