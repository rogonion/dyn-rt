# dyn-rt-manipulation

Dynamic manipulation of reflected data: the `DynObject` entrypoint (borrowed-mut
`new`, read-only `read_only`, or `owned`) with `get` / `set` / `delete` /
`for_each` at a JSONPath (text, parsed segment, or parsed segments), the pure
function forms of the same use cases, string-path adapter helpers, and
`are_equal` deep comparison. Works on any `Reflect` type — `EntityMap`, native
structs, `serde_json::Value` (feature `serde-json` on `dyn-rt-reflect`), …
Manipulation does no conversion: a `set` value must already match the
destination type.

Features:

- `DynObject` — stateful wrapper over a `Source` (shared / borrowed-mut / owned) with `get` / `set` / `delete` / `for_each` taking any `PathInput`
- pure use cases: `get`, `set`, `delete`, `for_each` over parsed `RecursiveDescentSegments`
- string-path adapters: `get_str` / `set_str` / `delete_str` / `for_each_str` (parsing via jsonpath's regex tokenizer)
- `are_equal` / `are_equal_with` deep comparison (with a custom-equality hook)
- `PathCursor` domain type for walking parsed segments
- one closed `ManipulationError` enum

Use cases:

- get/set/delete values inside any reflected tree by JSONPath, without parsing paths at the call site
- the `get value at path` step for converter-style directives (schema layer builds on this)
- bulk visiting of wildcard matches (`for_each`) and deep-equality checks in tests

## Contents

- **domain**
  - [`src/domain.rs`](#srcdomainrs) — `PathCursor`
- **adapters**
  - [`src/adapters/mod.rs`](#srcadaptersmodrs) — `get_str` / `set_str` / `delete_str` / `for_each_str`
- **application**
  - [`src/application/object.rs`](#srcapplicationobjectrs) — `DynObject`, `Source`, `PathInput`
  - [`src/application/get.rs`](#srcapplicationgetrs) — `get`
  - [`src/application/set.rs`](#srcapplicationsetrs) — `set`
  - [`src/application/delete.rs`](#srcapplicationdeleters) — `delete`
  - [`src/application/for_each.rs`](#srcapplicationfor_eachrs) — `for_each`
  - [`src/application/are_equal.rs`](#srcapplicationare_equalrs) — `are_equal`, `are_equal_with`, `CustomEqualFn`
- [`src/error.rs`](#srcerrorrs) — `ManipulationError` (variant brief + example)

## `src/domain.rs`

Domain types for walking a parsed JSONPath (port of go-json's
`internal.PathSegmentsIndexes`).

### `PathCursor`

- represents: position while walking a `RecursiveDescentSegments` — `recursive` (which `..`-separated group), `collection` (which segment in the group), `last_recursive`
- methods: `start(segment_count)`, `is_terminal(groups)`, `is_group_end(groups)`, `next_in_group()`, `next_group()`

#### example(s)

```rust
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_manipulation::domain::PathCursor;

let segments = parse_path(&RegexPathTokenizer, "$.a.b");
let group_len = segments.0[0].0.len();
let mut cursor = PathCursor::start(segments.0.len());
assert_eq!((cursor.recursive, cursor.collection), (0, 0));
assert!(!cursor.is_terminal(&segments));

let mut steps = 0;
while !cursor.is_terminal(&segments) {
    cursor = cursor.next_in_group();
    steps += 1;
}
assert_eq!(steps, group_len - 1);
assert!(cursor.is_terminal(&segments));
assert!(cursor.is_group_end(&segments));
```

## `src/adapters/mod.rs`

String-path entry points: parse with jsonpath's regex tokenizer, then delegate
to the application use cases.

### `get_str` / `set_str` / `delete_str` / `for_each_str`

- represent: `get_str(source, path) -> Vec<&dyn Reflect>`, `set_str(source, path, value) -> usize` (values set), `delete_str(source, path) -> usize` (values removed), `for_each_str(source, path, callback)`

#### example(s)

```rust
use dyn_rt_manipulation::adapters::{delete_str, get_str, set_str};
use dyn_rt_reflect::{box_reflect, entity_map};

let mut source = box_reflect(entity_map! {
    "a" => entity_map! { "b" => box_reflect(1i64) },
});

let found = get_str(&*source, "$.a.b").unwrap();
assert_eq!(found[0].reflect_scalar_i64(), Some(1));

let set_count = set_str(&mut *source, "$.a.b", &box_reflect(7i64)).unwrap();
assert_eq!(set_count, 1);
assert_eq!(get_str(&*source, "$.a.b").unwrap()[0].reflect_scalar_i64(), Some(7));

let removed = delete_str(&mut *source, "$.a.b").unwrap();
assert_eq!(removed, 1);
// a get at a now-missing path yields no values (empty vec, not an error)
assert!(get_str(&*source, "$.a.b").unwrap().is_empty());
```

## `src/application/object.rs`

The stateful entrypoint wrapper over the pure use cases (Rust analogue of go's
`object.Object` / js's `JSObject`).

### `Source<'a>`

- represents: how a `DynObject` holds its source — `Shared(&dyn Reflect)` (read-only; `set`/`delete` fail), `Borrowed(&mut dyn Reflect)`, `Owned(Box<dyn Reflect>)`
- methods: `as_reflect()`, `as_reflect_mut() -> Option<&mut dyn Reflect>`, `into_owned()` (deep-clones borrowed/shared sources)

### `PathInput<'a>`

- represents: a path in any representation — `Text(&str)` (e.g. `$.a[0].b`), `Segment(&RecursiveDescentSegment)`, `Segments(&RecursiveDescentSegments)`; `From` impls make `obj.get("$.a.b")` work directly

### `DynObject<'a>`

- represents: source + the four operations — `new(&mut dyn Reflect)`, `read_only(&dyn Reflect)`, `owned(Box<dyn Reflect>)`; `source()` / `source_mut()` / `into_source()`
- methods: `get(path) -> Vec<&dyn Reflect>`, `set(path, value) -> usize`, `delete(path) -> usize`, `for_each(path, callback) -> ()`
- holds no result state (no last-error counters)

#### example(s)

```rust
use dyn_rt_manipulation::application::DynObject;
use dyn_rt_reflect::{box_reflect, entity_map};

let mut source = box_reflect(entity_map! {
    "a" => entity_map! {
        "b" => box_reflect(1i64),
        "c" => box_reflect(vec![box_reflect(2i64), box_reflect(3i64)]),
    },
    "name" => box_reflect("Alice".to_string()),
});

let mut obj = DynObject::new(&mut *source);

// get: single value and wildcard matches
assert_eq!(obj.get("$.a.b").unwrap()[0].reflect_scalar_i64(), Some(1));
assert_eq!(obj.get("$.a.c[*]").unwrap().len(), 2);

// set: returns the number of values set
assert_eq!(obj.set("$.a.b", &box_reflect(42i64)).unwrap(), 1);
assert_eq!(obj.get("$.a.b").unwrap()[0].reflect_scalar_i64(), Some(42));

// delete: returns the number of values removed; a later get finds nothing
assert_eq!(obj.delete("$.name").unwrap(), 1);
assert!(obj.get("$.name").unwrap().is_empty());

// for_each visits every wildcard match until the callback returns false
let mut visited = Vec::new();
obj.for_each("$.a.c[*]", &mut |v| {
    visited.push(v.reflect_scalar_i64().unwrap());
    true
})
.unwrap();
assert_eq!(visited, vec![2, 3]);

// an owned source needs no separate owner
let owned_obj = DynObject::owned(box_reflect(entity_map! { "x" => box_reflect(1i64) }));
assert_eq!(owned_obj.get("$.x").unwrap()[0].reflect_scalar_i64(), Some(1));
let _back = owned_obj.into_source();
```

## `src/application/get.rs`

### `get`

- represents: `get<'a>(source: &'a dyn Reflect, segments: &RecursiveDescentSegments) -> Result<Vec<&'a dyn Reflect>, ManipulationError>` — all values matching the path (wildcards yield many)

## `src/application/set.rs`

### `set`

- represents: `set(source: &mut dyn Reflect, segments, value: &dyn Reflect) -> Result<usize, ManipulationError>` — applies `value` at the path (via `reflect_apply`; NO conversion — the value must already match the destination type) and returns the count set

## `src/application/delete.rs`

### `delete`

- represents: `delete(source: &mut dyn Reflect, segments) -> Result<usize, ManipulationError>` — removes the value(s) at the path, returning the count removed

#### example(s)

```rust
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_manipulation::application::{delete, get, set};
use dyn_rt_reflect::{box_reflect, entity_map};

let mut source = box_reflect(entity_map! {
    "a" => entity_map! { "b" => box_reflect(1i64) },
});
let segments = parse_path(&RegexPathTokenizer, "$.a.b");

let values = get(&*source, &segments).unwrap();
assert_eq!(values[0].reflect_scalar_i64(), Some(1));

assert_eq!(set(&mut *source, &segments, &box_reflect(9i64)).unwrap(), 1);
assert_eq!(get(&*source, &segments).unwrap()[0].reflect_scalar_i64(), Some(9));

assert_eq!(delete(&mut *source, &segments).unwrap(), 1);
assert!(get(&*source, &segments).unwrap().is_empty());
```

## `src/application/for_each.rs`

### `for_each`

- represents: `for_each(source: &dyn Reflect, segments, callback: &mut dyn FnMut(&dyn Reflect) -> bool)` — visits every match at the path until the callback returns `false`

## `src/application/are_equal.rs`

### `are_equal` / `are_equal_with` / `CustomEqualFn`

- represent: deep comparison of two reflected values — `are_equal(left, right) -> bool`, and `are_equal_with(left, right, custom: CustomEqualFn)` where `CustomEqualFn = fn(&dyn Reflect, &dyn Reflect) -> bool` overrides leaf comparison

#### example(s)

```rust
use dyn_rt_manipulation::application::{are_equal, for_each};
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_reflect::{box_reflect, entity_map};

let left = box_reflect(entity_map! { "a" => box_reflect(vec![box_reflect(1i64), box_reflect(2i64)]) });
let right = box_reflect(entity_map! { "a" => box_reflect(vec![box_reflect(1i64), box_reflect(2i64)]) });
assert!(are_equal(&*left, &*right));
assert!(!are_equal(&*left, &box_reflect(entity_map! { "a" => box_reflect(1i64) })));

// for_each over a wildcard, stopping early
let source = box_reflect(entity_map! { "c" => box_reflect(vec![box_reflect(2i64), box_reflect(3i64), box_reflect(4i64)]) });
let segments = parse_path(&RegexPathTokenizer, "$.c[*]");
let mut seen = Vec::new();
for_each(&*source, &segments, &mut |v| {
    seen.push(v.reflect_scalar_i64().unwrap());
    seen.len() < 2 // stop after two
})
.unwrap();
assert_eq!(seen, vec![2, 3]);
```

## `src/error.rs`

One closed error enum; adapters translate native failures (path parsing,
reflection) into these variants.

### `ManipulationError`

- `PathSegmentInvalid { message }` — the path (or a segment) is structurally invalid: empty segment list, unsupported segment for the value's kind, slice bound out of range
- `ValueAtPathSegmentInvalid { message }` — the value at a segment is missing/unusable: map key absent, index out of bounds, nil source
- `ReflectApply { source: ReflectError }` — applying a `set` value onto the destination failed (no conversion is attempted; the reflect error is carried as `Error::source()`)

#### example(s)

```rust
use dyn_rt_manipulation::adapters::{get_str, set_str};
use dyn_rt_manipulation::error::ManipulationError;
use dyn_rt_reflect::{box_reflect, entity_map};

// index out of range -> ValueAtPathSegmentInvalid
let source = box_reflect(vec![box_reflect(1i64)]);
let outcome = get_str(&*source, "$[5]");
assert!(matches!(
    outcome,
    Err(ManipulationError::ValueAtPathSegmentInvalid { .. })
));

// key segment against a scalar -> PathSegmentInvalid
let scalar = box_reflect(1i64);
let outcome = get_str(&*scalar, "$.a");
assert!(matches!(outcome, Err(ManipulationError::PathSegmentInvalid { .. })));

// set with a mismatched type (no conversion) -> ReflectApply
let mut source = box_reflect(entity_map! { "a" => box_reflect(1i64) });
let outcome = set_str(&mut *source, "$.a", &box_reflect("text".to_string()));
assert!(matches!(outcome, Err(ManipulationError::ReflectApply { .. })));
```
