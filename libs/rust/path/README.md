# dyn-rt-path

JSONPath parsing into a deconstructed AST (`RecursiveDescentSegments`) via named regexes (`RegexPathTokenizer` adapter), with `Display` rendering back to path text. Keys, indexes (incl. negative), slices, unions, wildcards, recursive descent. Filter selectors intentionally unsupported. Also home to `PathRegistry`: a named registry of canonical path patterns with kind-aware matching and lineage queries. Usable independently; facade: `dyn_rt::path`.

```rust
use dyn_rt::path;

let segments = path::parse("$.store.book[0].title");
assert_eq!(segments.to_string(), "$.store.book[0].title");
assert_eq!(path::parse("$[0,-1]").to_string(), "$[0,-1]");   // union, negative index
assert_eq!(path::parse("$.a[1:8:2]").to_string(), "$.a[1:8:2]"); // slice
assert_eq!(path::parse("$..City[*]").to_string(), "$..City.*"); // recursive descent
```

## Path registry

```rust
use dyn_rt::path::{self, Direction, FindConfig, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = PathRegistry::new();

// register canonical patterns (alias spellings like $["store"].book collide with $.store.book)
register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "price", "$.store.book[*].price", (), SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "default", "$[*]", (), SetMode::FailIfExists).unwrap();

// kind-aware matching against a concrete path, best score first:
// exact literals (direct family) > wildcards (cousins) > recursive descent (clan) > root default
let hits = registry.matching(&path::parse("$.store.book[0].price"));
assert_eq!(hits[0].0.name, "book");    // exact ancestor wins
assert_eq!(hits[1].0.name, "price");   // wildcard-involving pattern next
assert_eq!(hits[2].0.name, "default"); // root-level `$[*]` last

// lineage queries answer nearest-first (parent before grandparent, …);
// lineage is exact-path family — wildcard patterns are matched, not ancestors
let price = PathPattern::new(path::parse("$.store.book[*].price")).unwrap();
let up = registry.find(&price, &FindConfig::new(Direction::Up).include_self(false));
assert_eq!(up[0].name, "book");
```

Full examples: <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/path.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
