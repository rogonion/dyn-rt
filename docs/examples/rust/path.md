# Examples — `path` (Rust)

Module crate: `dyn-rt-path` (`libs/rust/path`), facade `dyn_rt::path`.
Feature `path` (in `default`).

Parses JSONPath strings into a deconstructed AST (`RecursiveDescentSegments`)
via named regexes (`RegexPathTokenizer` adapter), and every AST node has a
`Display` impl that renders it back to path text.

## Parsing

```rust
use dyn_rt::path::{self, RegexPathTokenizer, parse_path};

let segments = path::parse("$.store.book[0].title");
println!("{segments}"); // $.store.book[0].title

// explicit tokenizer form (same result):
let same = parse_path(&RegexPathTokenizer, "$.store.book[0].title");
```

## Selector kinds

```rust
use dyn_rt::path;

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
use dyn_rt::path;

let segs = path::parse("$[?(@.price < 10)]");
println!("{segs}"); // $['?(@.price < 10)']
```

## Single-segment extraction

```rust
use dyn_rt::path::{RegexPathTokenizer, extract_segment};

let seg = extract_segment(&RegexPathTokenizer, "[0]");
println!("{seg}"); // [0]
```

## Using a parsed path with manipulation

`DynObject::get`/`set`/`delete` accept a path string, a parsed
`RecursiveDescentSegments`, or a single segment — see
[manipulation.md](manipulation.md).

## Path registry

`PathRegistry<V>` (domain, `src/domain/registry.rs`) is a named registry of
canonical path patterns — the building block for path-keyed stores such as
converter/validator registries, subscription tables, and the (separate)
reactive signal engine. Patterns are stored canonically, so `$['a'].b` and
`$.a.b` are the same pattern and cannot be registered twice under different
names. Filter selectors are rejected at registration. Registration goes
through `register_path` (application), which parses + validates + sets in one
step:

```rust
use dyn_rt::path::{self, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = PathRegistry::new();
register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", 0, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "price", "$.store.book[*].price", 1, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "default", "$[*]", 2, SetMode::FailIfExists).unwrap();

// alias spelling of an already-registered canonical path errors...
assert!(register_path(&RegexPathTokenizer, &mut registry, "alias", "$['store']['book']", 9, SetMode::Override).is_err());
// ...and so does re-registering a name under FailIfExists
assert!(register_path(&RegexPathTokenizer, &mut registry, "book", "$.store.book", 9, SetMode::FailIfExists).is_err());
// Override replaces the same-named entry in place (insertion order kept)
registry.set("book", path::PathPattern::new(path::parse("$.store.book")).unwrap(), 42, SetMode::Override).unwrap();
assert_eq!(registry.get("book").unwrap().value, 42);
assert_eq!(registry.names(), vec!["book", "price", "default"]);
```

### Matching a concrete path — score tiers

`matching(&concrete_path)` returns every registered pattern that prefix-matches
the concrete path, best score first. The score tiers mirror the family
analogy: exact literal patterns (direct family) beat wildcard-involving
patterns (cousins — same collection), which beat recursive-descent patterns
(clan — not necessarily the same lineage), which beat root-level patterns
(`$`, `$[*]`, `$.*` — the "default" tier that matches everything). Within a
tier: more literal segments, then fewer wildcards, then longer patterns win.
Matching is kind-aware: an `Index` pattern never matches a `Key` segment, a
`Wildcard` matches either, a `Slice` counts as a wildcard (coarse range check).

```rust
use dyn_rt::path::{self, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = PathRegistry::new();
register_path(&RegexPathTokenizer, &mut registry, "bexact", "$.b.c", 0, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "bwild", "$.b.*", 1, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "desc", "$..b", 2, SetMode::FailIfExists).unwrap();
register_path(&RegexPathTokenizer, &mut registry, "default", "$[*]", 3, SetMode::FailIfExists).unwrap();

let hits = registry.matching(&path::parse("$.b.c"));
let names: Vec<&str> = hits.iter().map(|(e, _)| e.name.as_str()).collect();
assert_eq!(names, vec!["bexact", "bwild", "desc", "default"]);
```

### Lineage queries — nearest first

The registry maintains a segment trie next to the insertion-ordered entry
list, so family queries answer in tree order — nearest relative first — not
insertion order. Lineage is exact-path family: a `..` (descent) boundary is a
sentinel edge, so `$..a.b` is an ancestor of `$..a.b.c` but NOT related to
`$.a.b` as direct family.

```rust
use dyn_rt::path::{self, Direction, FindConfig, PathPattern, PathRegistry, RegexPathTokenizer, SetMode, register_path};

let mut registry = PathRegistry::new();
for (name, p) in [("root", "$"), ("a", "$.a"), ("ab", "$.a.b"), ("abc", "$.a.b.c"), ("ax", "$.a.x")] {
    register_path(&RegexPathTokenizer, &mut registry, name, p, (), SetMode::FailIfExists).unwrap();
}

let abc = PathPattern::new(path::parse("$.a.b.c")).unwrap();
let names: Vec<&str> = registry.ancestors(&abc).iter().map(|e| e.name.as_str()).collect();
assert_eq!(names, vec!["ab", "a", "root"]); // parent, grandparent, root

assert_eq!(registry.parent(&abc).unwrap().name, "ab");
let names: Vec<&str> = registry.children(&PathPattern::new(path::parse("$.a")).unwrap()).iter().map(|e| e.name.as_str()).collect();
assert_eq!(names, vec!["ab", "ax"]); // sorted by canonical path
let names: Vec<&str> = registry.descendants(&PathPattern::new(path::parse("$.a")).unwrap()).iter().map(|e| e.name.as_str()).collect();
assert_eq!(names, vec!["ab", "ax", "abc"]); // children first, then grandchildren
let names: Vec<&str> = registry.relatives(&PathPattern::new(path::parse("$.a.b")).unwrap()).iter().map(|e| e.name.as_str()).collect();
assert_eq!(names, vec!["ax"]); // siblings share the same parent

// configured find: direction, include_self, max_depth — still nearest first
let ab = PathPattern::new(path::parse("$.a.b")).unwrap();
let up: Vec<&str> = registry.find(&ab, &FindConfig::new(Direction::Up)).iter().map(|e| e.name.as_str()).collect();
assert_eq!(up, vec!["ab", "a", "root"]); // include_self defaults to true
let near: Vec<&str> = registry
    .find(&ab, &FindConfig::new(Direction::Both).include_self(true).max_depth(1))
    .iter()
    .map(|e| e.name.as_str())
    .collect();
assert_eq!(near, vec!["ab", "a", "abc"]);
```

`remove(name)` prunes the entry from both the list and the lineage trie.
