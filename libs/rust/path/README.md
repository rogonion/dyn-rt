# dyn-rt-path

JSONPath parsing into a deconstructed AST (`RecursiveDescentSegments`) via named regexes (`RegexPathTokenizer` adapter), with `Display` rendering back to path text. Keys, indexes (incl. negative), slices, unions, wildcards, recursive descent. Filter selectors intentionally unsupported. Also home to `PathRegistry` — a named, insertion-ordered store of canonical path patterns — and the `LineageIndex` port (family tree + score matching over those patterns) with a default `TrieLineageIndex` adapter. Usable independently; facade: `dyn_rt::path`.

```rust
use dyn_rt::path;

let segments = path::parse("$.store.book[0].title");
assert_eq!(segments.to_string(), "$.store.book[0].title");
assert_eq!(path::parse("$[0,-1]").to_string(), "$[0,-1]");   // union, negative index
assert_eq!(path::parse("$.a[1:8:2]").to_string(), "$.a[1:8:2]"); // slice
assert_eq!(path::parse("$..City[*]").to_string(), "$..City.*"); // recursive descent
```

## Path registry + lineage index

`PathRegistry` only maintains the ordered entries; lineage (family tree) and
score matching live behind the `LineageIndex` port, fed via
`set_with_lineage`/`remove_with_lineage`. The default adapter is
`TrieLineageIndex` (segment trie + recursive-descent index).

```rust
use dyn_rt::path::{
    self, Direction, FindConfig, PathPattern, PathRegistry, RegexPathTokenizer, SetMode,
    TrieLineageIndex, register_path, set_with_lineage, lineage_find, lineage_matching,
};

let mut registry = PathRegistry::new();
let mut index = TrieLineageIndex::new();

// register canonical patterns (alias spellings like $["store"].book collide with $.store.book)
for (name, p) in [("book", "$.store.book"), ("price", "$.store.book[*].price"), ("default", "$[*]")] {
    let pat = PathPattern::new(path::parse(p)).unwrap();
    set_with_lineage(&mut registry, &mut index, name, pat, (), SetMode::FailIfExists).unwrap();
}

// score matching against a concrete path, best first:
// exact literals (direct family) > wildcards (cousins) > recursive descent (clan) > root default
let hits = lineage_matching(&registry, &index, &path::parse("$.store.book[0].price"));
assert_eq!(hits[0].0.name, "book");    // exact ancestor wins
assert_eq!(hits[1].0.name, "price");   // wildcard-involving pattern next
assert_eq!(hits[2].0.name, "default"); // root-level `$[*]` last

// lineage queries answer nearest-first (parent before grandparent, …)
let price = PathPattern::new(path::parse("$.store.book[*].price")).unwrap();
let up = lineage_find(&registry, &index, &price, &FindConfig::new(Direction::Up).include_self(false));
assert_eq!(up[0].name, "book");
```

Full examples: <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/path.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
