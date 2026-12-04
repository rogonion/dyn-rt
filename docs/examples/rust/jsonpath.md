# Examples — `jsonpath` (Rust)

Module crate: `dyn-rt-jsonpath` (`libs/rust/jsonpath`), facade `dyn_rt::jsonpath`.
Feature `jsonpath` (in `default`).

Parses JSONPath strings into a deconstructed AST (`RecursiveDescentSegments`)
via named regexes (`RegexPathTokenizer` adapter), and every AST node has a
`Display` impl that renders it back to path text.

## Parsing

```rust
use dyn_rt::jsonpath::{self, RegexPathTokenizer, parse_path};

let segments = path::parse("$.store.book[0].title");
println!("{segments}"); // $.store.book[0].title

// explicit tokenizer form (same result):
let same = parse_path(&RegexPathTokenizer, "$.store.book[0].title");
```

## Selector kinds

```rust
use dyn_rt::jsonpath;

println!("{}", path::parse("$[0,-1]"));    // union incl. negative index: $[0,-1]
println!("{}", path::parse("$.a[1:8:2]"));  // slice: $.a[1:8:2]
println!("{}", path::parse("$.a[*]"));      // wildcard: $.a.*
println!("{}", path::parse("$..City[*]"));  // recursive descent: $..City.*
```

The AST: `RecursiveDescentSegments(Vec<RecursiveDescentSegment>)`, each
segment holding a `PathSelector` — `Root`, `Key(String)`, `Index(isize)`
(negative indexes supported), `Slice{..}`, `Union(Vec<PathSelector>)`,
`Wildcard`, `RecursiveDescent`, or `Unrecognized`.

## Unsupported: filter selectors

Filter selectors (`[?(@.price < 10)]`) are intentionally not supported; the
token parses as an unrecognized bracket key instead of failing:

```rust
use dyn_rt::jsonpath;

let segs = path::parse("$[?(@.price < 10)]");
println!("{segs}"); // $['?(@.price < 10)']
```

## Single-segment extraction

```rust
use dyn_rt::jsonpath::{RegexPathTokenizer, extract_segment};

let seg = extract_segment(&RegexPathTokenizer, "[0]");
println!("{seg}"); // [0]
```

## Using a parsed path with manipulation

`DynObject::get`/`set`/`delete` accept a path string, a parsed
`RecursiveDescentSegments`, or a single segment — see
[manipulation.md](manipulation.md).

## Path registry (port) + lineage index

`PathRegistry<V>` is a **port** (domain, `src/domain/registry.rs`) — a named,
**insertion-ordered store** of canonical path patterns with a
[`LineageIndex`](src) attached, exposed via `registry.lineage()`. Patterns are
stored canonically, so `$['a'].b` and `$.a.b` are the same pattern and cannot
be registered twice under different names. Filter selectors are rejected at
registration. Registration goes through `register_path` (application), which
parses + validates + sets in one step:

```rust
use dyn_rt::jsonpath::{ComposedPathRegistry, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = ComposedPathRegistry::new();
register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", 0, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "price", "$.store.book[*].price", 1, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "rootwild", "$[*]", 2, SetMode::FailIfExists).unwrap();

// alias spelling of an already-registered canonical path errors...
assert!(register_path(&RegexPathTokenizer, &mut registry, "alias", "$['store']['book']", 9, SetMode::Override).is_err());
// ...and so does re-registering a name under FailIfExists
assert!(register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", 9, SetMode::FailIfExists).is_err());
// Override replaces the same-named entry in place (insertion order kept)
registry.set("book", dyn_rt::jsonpath::PathPattern::new(dyn_rt::jsonpath::parse("$.store.book")).unwrap(), 42, SetMode::Override).unwrap();
assert_eq!(registry.get("book").unwrap().value, 42);
assert_eq!(registry.names(), vec!["book", "price", "rootwild"]);
```

Implementations live in adapters: the default `ComposedPathRegistry`
(`src/adapters/composed_registry.rs`) keeps the entries vec and a
`LineageIndex` as **separate** structures, wiring the index's `on_set` /
`on_remove` hooks on every mutation (`ComposedPathRegistry::with_index` plugs
in any custom `LineageIndex`); a **merged** adapter (entries stored at the
index's trie leaves, one structure total) can implement the port directly —
that is the point of making the registry itself a port.

Everything beyond the ordered entries — the family tree (parent/ancestors/
children/descendants/relatives, configured find) and score matching of a
concrete path — lives behind the **`LineageIndex` port**
(`src/domain/lineage.rs`). Each match hit carries the core `ScoreFields` plus
an open `extend: EntityMap` for adapter-plugged scoring metadata. The default
index is `TrieLineageIndex` (`src/adapters/lineage_trie.rs`): a segment trie
(exact lineage, nearest first) **plus a recursive-descent index** —
registered patterns containing `..` are additionally matched by subsequence
against the query, so for `$.store.book[0].price` the registered `$..book`
and `$..book..price` join the lineage result at their effective depths.

### Lineage queries — nearest first

```rust
use dyn_rt::jsonpath::{ComposedPathRegistry, Direction, FindConfig, PathPattern, PathRegistry, SetMode, parse};

let mut registry = ComposedPathRegistry::new();
for (name, p) in [("root", "$"), ("a", "$.a"), ("ab", "$.a.b"), ("abc", "$.a.b.c"), ("ax", "$.a.x")] {
    let pat = PathPattern::new(parse(p)).unwrap();
    registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
}
let index = registry.lineage();

let abc = PathPattern::new(parse("$.a.b.c")).unwrap();
assert_eq!(index.ancestors(&abc), vec!["ab", "a", "root"]); // parent, grandparent, root

assert_eq!(index.parent(&abc).as_deref(), Some("ab"));
let a = PathPattern::new(parse("$.a")).unwrap();
assert_eq!(index.children(&a), vec!["ab", "ax"]); // sorted by canonical path
assert_eq!(index.descendants(&a), vec!["ab", "ax", "abc"]); // children first, then grandchildren
let ab = PathPattern::new(parse("$.a.b")).unwrap();
assert_eq!(index.relatives(&ab), vec!["ax"]); // siblings share the same parent

// configured find: direction, include_self, max_depth — still nearest first
assert_eq!(index.find(&ab, &FindConfig::new(Direction::Up)), vec!["ab", "a", "root"]); // include_self defaults to true
let near = index.find(&ab, &FindConfig::new(Direction::Both).include_self(true).max_depth(1));
assert_eq!(near, vec!["ab", "a", "abc"]);
```

Descent patterns join the lineage via the descent index:

```rust
use dyn_rt::jsonpath::{ComposedPathRegistry, Direction, FindConfig, PathPattern, PathRegistry, SetMode, parse};

let mut registry = ComposedPathRegistry::new();
for (name, p) in [("root", "$"), ("book", "$.store.book"), ("descbook", "$..book"), ("descprice", "$..book..price")] {
    let pat = PathPattern::new(parse(p)).unwrap();
    registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
}
let query = PathPattern::new(parse("$.store.book[0].price")).unwrap();
let both = registry.lineage().find(&query, &FindConfig::new(Direction::Both));
// $..book..price matches the whole path (self level), then $..book and
// $.store.book tie at distance 2 (canonical order), root last
assert_eq!(both, vec!["descprice", "descbook", "book", "root"]);
```

### Matching a concrete path — score tiers

`registry.lineage().matching(&concrete_path)` returns every registered pattern
that prefix-matches the concrete path, best score first. The score tiers
mirror the family analogy: exact literal patterns (direct family) beat
wildcard-involving patterns (cousins — same collection), which beat
recursive-descent patterns (clan — not necessarily the same lineage), which
beat root-level patterns (`$`, `$[*]`, `$.*` — least specific, they match
every path). Within a tier: more literal segments, then fewer wildcards, then
longer patterns win. Matching is kind-aware: an `Index` pattern never matches
a `Key` segment, a `Wildcard` matches either, a `Slice` counts as a wildcard
(coarse range check). Note: a root-level pattern is NOT a "default" — `$` is
the root object, an ordinary path; a default is whatever the consumer
explicitly designates (e.g. the default slot in [jsonpath-notebook.md](jsonpath-notebook.md)),
never inferred from `$` or `*`.

```rust
use dyn_rt::jsonpath::{ComposedPathRegistry, PathPattern, PathRegistry, SetMode, parse};

let mut registry = ComposedPathRegistry::new();
for (name, p) in [("bexact", "$.b.c"), ("bwild", "$.b.*"), ("desc", "$..b"), ("rootwild", "$[*]")] {
    let pat = PathPattern::new(parse(p)).unwrap();
    registry.set(name, pat, (), SetMode::FailIfExists).unwrap();
}
let hits = registry.lineage().matching(&parse("$.b.c"));
let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
assert_eq!(names, vec!["bexact", "bwild", "desc", "rootwild"]);
```

`index.tree()` returns the family tree as a DFS snapshot (`LineageNode`);
`index.linear()` returns the single linear vec of entry names in DFS pre-order.
`registry.remove(name)` prunes the entry from both the registry and its index.
