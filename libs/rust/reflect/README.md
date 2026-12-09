# dyn-rt-reflect (+ dyn-rt-reflect-derive)

General-purpose runtime reflection over Rust's own types — the go-`reflect`
analogue.

Features:

- the root `Reflect` trait — dynamic clone, downcast, structural apply,
  zero-value construction, stable string
- shape traits for scalars, sequences, maps, structs, enums, tuples, and
  indirections
- impls for all primitives, `String`, `Vec`/arrays, `HashMap`/`BTreeMap`/
  `EntityMap`, `Box`/`Rc`/`Arc`/`Mutex`/`RefCell`, `Option`, tuples, and the
  serde value types (features `serde-json`/`serde-yaml`/`serde-toml`)
- derive macros (`dyn-rt-reflect-derive`, re-exported here) for user types

Use cases:

- build dynamic trees of native values that can be cloned, downcast,
  inspected, and edited by name/index at runtime
- the substrate for dyn-rt's manipulation, schema, and metadatamodel modules
- passing values through the jupyter-server envelope metadata

## Contents

- **domain**
  - [`src/domain.rs`](#srcdomainrs)
    - [`Reflect`](#reflect-root-trait) · [`ReflectScalar`](#reflectscalar) · [`ReflectSequence`](#reflectsequence) · [`ReflectMap`](#reflectmap) · [`ReflectStruct`](#reflectstruct) · [`ReflectEnum`](#reflectenum) · [`ReflectTuple`](#reflecttuple) · [`ReflectIndirection`](#reflectindirection) · [`ReflectKind` / `ReflectRef` / `TypeInfo`](#reflectkind-reflectrefreflectrefmut-typeinfofieldinfovariantinfo)
  - [`src/error.rs`](#srcerrorrs) — `ReflectError` (variant brief + example)
- **adapters**
  - [`src/adapters/built_in/scalar/`](#srcadaptersbuilt_inscalar-primitivesrs-unitrs) — primitives, `String`, `()`
  - [`src/adapters/built_in/sequence/`](#srcadaptersbuilt_insequence-vecrs-arrayrs) — `Vec<T>`, `[T; N]`
  - [`src/adapters/built_in/map/`](#srcadaptersbuilt_inmap-hash_maprs-btree_maprs-entity_maprs) — `HashMap`, `BTreeMap`, `EntityMap`, `box_reflect`, `entity_map!`
  - [`src/adapters/built_in/enum/option.rs`](#srcadaptersbuilt_inenumoptionrs) — `Option<T>`
  - [`src/adapters/built_in/indirection/`](#srcadaptersbuilt_inindirection-boxrs-shared_ptrrs-mutexrs-ref_cellrs) — `Box`, `Rc`/`Arc`, `Mutex`, `RefCell`
  - [`src/adapters/built_in/struct/tuple.rs`](#srcadaptersbuilt_instructtuplers) — tuples
  - [`src/adapters/built_in/unknown/`](#srcadaptersbuilt_inunknown-nativers-fallbackrs) — `Native`, fallback
  - [`src/adapters/extensions/`](#srcadaptersextensions-deserrs-serde_jsonrs-serde_yamlrs-serde_tomlrs) — deser helpers
  - [`../reflect-derive`](#reflect-derive) — derive macros
- **application**
  - [`src/application.rs`](#srcapplicationrs)
    - [`kind_of` / `stable_string`](#kind_of--stable_string) · [`as_*` accessors](#as_sequence--as_map--as_struct--as_enum--as_indirection--as_scalar--_mut-variants) · [`children`](#children) · [`reflect_with_inner`](#reflect_with_inner--reflect_with_inner_mut)

## `src/domain.rs`

The domain model: the root `Reflect` trait, the shape traits that route a
value into its structural sub-category, and the kind/routing/registry types.
Nothing here does IO; `regex`/`serde` are not involved at this layer.

### `Reflect` (root trait)

What it represents: the erased root every reflected value implements. Purpose:

- `reflect_clone` — deep clone preserving the concrete type
- `reflect_as_any` / `reflect_as_any_mut` / `reflect_into_any` — downcast the erasure boundary
- `reflect_apply` — structural in-place write
- `reflect_zero` — fresh zero/default instance when constructible
- `reflect_stable_string` — stable string form (signatures/keys/display)
- `reflect_ref` / `reflect_ref_mut` — route into the shape traits
- `reflect_kind` / `reflect_type_info` — type-level kind and static metadata

#### usage

Call the trait methods on `&dyn Reflect` / `Box<dyn Reflect>` values obtained
from the adapters (e.g. `box_reflect`) or from a container's elements.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectKind, box_reflect, kind_of};

let boxed = box_reflect(vec![1i64, 2, 3]);
assert_eq!(kind_of(boxed.as_ref()), ReflectKind::Sequence);
// reflect_clone is a deep clone that preserves the concrete type
let cloned = boxed.reflect_clone();
assert_eq!(cloned.reflect_stable_string(), boxed.reflect_stable_string());
// reflect_as_any downcasts to the concrete type
assert_eq!(
    boxed.reflect_as_any().downcast_ref::<Vec<i64>>(),
    Some(&vec![1, 2, 3])
);
```

### `ReflectScalar`

What it represents: leaf values (numbers, bool, String). Purpose: typed scalar
readers, each returning `Option`:

- `reflect_scalar_i64`
- `reflect_scalar_f64`
- `reflect_scalar_bool`
- `reflect_scalar_string`

#### usage

Read a scalar out of any `&dyn Reflect` without downcasting.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect};

assert_eq!(box_reflect(42i64).reflect_scalar_i64(), Some(42));
assert_eq!(box_reflect(true).reflect_scalar_bool(), Some(true));
assert_eq!(
    box_reflect("hi".to_string()).reflect_scalar_string().as_deref(),
    Some("hi")
);
// a non-scalar value -> None
assert_eq!(box_reflect(vec![1i64]).reflect_scalar_string(), None);
```

### `ReflectSequence`

What it represents: ordered indexed collections (`Vec<T>`, `[T; N]`).
Purpose:

- `reflect_get` / `reflect_set_index` / `reflect_push` / `reflect_delete_index` — indexed access and mutation
- `reflect_length` / `reflect_iter` — size and iteration
- `reflect_element_type_info` — element type metadata

#### usage

Reach a sequence through `application::as_sequence`, then index/iterate/mutate.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_sequence, box_reflect};

let v = box_reflect(vec![
    box_reflect(1i64) as Box<dyn Reflect>,
    box_reflect(2i64) as Box<dyn Reflect>,
]);
let seq = as_sequence(v.as_ref()).expect("sequence");
assert_eq!(seq.reflect_length(), 2);
assert_eq!(seq.reflect_get(1).unwrap().reflect_scalar_i64(), Some(2));
let items: Vec<i64> = seq
    .reflect_iter()
    .filter_map(|i| i.reflect_scalar_i64())
    .collect();
assert_eq!(items, [1, 2]);
// Vec<Box<dyn Reflect>> clones element-wise (never panics)
let cloned = v.reflect_clone();
assert_eq!(cloned.reflect_stable_string(), v.reflect_stable_string());
```

### `ReflectMap`

What it represents: key→value collections (`HashMap`, `BTreeMap`, `EntityMap`).
Purpose:

- `reflect_get` / `reflect_get_mut` / `reflect_set_key` / `reflect_delete_key` — keyed access and mutation
- `reflect_length` / `reflect_iter` / `reflect_iter_keys` — size and iteration
- `reflect_key_type_info` / `reflect_value_type_info` — key/value type metadata

#### usage

Reach a map through `application::as_map`; keys are themselves `&dyn Reflect`
(use `box_reflect("key".to_string())`).

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_map, box_reflect, entity_map};

let m = entity_map! { "name" => "ada".to_string(), "age" => 36i64 };
let map = as_map(&m).expect("map");
assert_eq!(map.reflect_length(), 2);
let name = map
    .reflect_get(&box_reflect("name".to_string()))
    .and_then(|v| v.reflect_scalar_string());
assert_eq!(name.as_deref(), Some("ada"));
```

### `ReflectStruct`

What it represents: struct shapes (derive `ReflectStruct`). Purpose:

- `reflect_field_infos` / `reflect_field_at` — positional field metadata and access
- `reflect_field(name)` / `reflect_field_index(name)` — name-based lookup (declared, possibly renamed, names)
- `reflect_field_count` / `reflect_iter_fields` — size and iteration

#### usage

Reach a struct through `application::as_struct`; fields are addressed by
(declared, possibly renamed) name.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectStruct, as_struct, kind_of, ReflectKind};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct User {
    #[reflect(rename = "ID")]
    id: Vec<i64>,
    #[reflect(skip)]
    token: String,
}

let u = User { id: vec![1], token: "s".into() };
assert_eq!(kind_of(&u), ReflectKind::Struct);
let st = as_struct(&u).expect("struct");
assert_eq!(st.reflect_field_count(), 1); // token skipped
assert_eq!(st.reflect_field_index("ID"), Some(0)); // renamed
assert!(u.reflect_zero().is_some()); // #[reflect(new)]
```

### `ReflectEnum`

What it represents: enum shapes (derive `ReflectEnum`, plus `Option<T>`).
Purpose:

- `reflect_active_variant` / `reflect_variants` — active variant name and the variant table
- `reflect_active_variant_payload` / `_mut` — the payload value of the active variant

#### usage

Reach an enum through `application::as_enum`; read the active variant name and
its payload.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectKind, as_enum, kind_of};

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum Shape {
    Circle(f64),
    Square(f64),
}

let s = Shape::Circle(1.5);
assert_eq!(kind_of(&s), ReflectKind::Enum);
let e = as_enum(&s).expect("enum");
assert_eq!(e.reflect_active_variant(), "Circle");
assert_eq!(
    e.reflect_active_variant_payload().unwrap().reflect_scalar_f64(),
    Some(1.5)
);
assert_eq!(s.reflect_stable_string(), "Circle(1.5)");
```

### `ReflectTuple`

What it represents: fixed-arity tuples (up to 16), implementing the struct
shape positionally.

#### usage

Same as `ReflectStruct`, with numeric field names.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_struct, box_reflect};

let t = box_reflect((1i64, "x".to_string()));
let st = as_struct(t.as_ref()).expect("tuple as struct");
assert_eq!(st.reflect_field_count(), 2);
assert_eq!(
    st.reflect_field("0").unwrap().reflect_scalar_i64(),
    Some(1)
);
```

### `ReflectIndirection`

What it represents: pointer-like wrappers (`Box`, `Rc`/`Arc`, `Mutex`,
`RefCell`). Purpose:

- `reflect_get_inner`(_mut) — callback access to the inner value
- `reflect_inner_ref` / `reflect_inner_mut` — direct inner access when available
- `reflect_set_inner` / `reflect_delete_inner` — inner replacement/removal
- `reflect_inner_type_info` — inner type metadata

#### usage

Use `application::reflect_with_inner` for scoped read access to the inner
value; `reflect_as_any` on the wrapper downcasts to the wrapper type itself.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect, reflect_with_inner};

let b = box_reflect(Box::new(7i64));
// downcast to the concrete wrapper type
assert_eq!(
    b.reflect_as_any().downcast_ref::<Box<i64>>().map(|b| **b),
    Some(7)
);
// scoped access to the inner value
let inner = reflect_with_inner(b.as_ref(), |v| v.reflect_scalar_i64()).unwrap();
assert_eq!(inner, Some(7));
```

### `ReflectKind`, `ReflectRef`/`ReflectRefMut`, `TypeInfo`/`FieldInfo`/`VariantInfo`

What they represent: the structural kind enum (`Scalar`/`Sequence`/`Map`/
`Struct`/`Enum`/`Tuple`/`Indirection`/`Unknown`), the read-only/mutable routing
enums returned by `reflect_ref`/`reflect_ref_mut`, and the static type
metadata (`TypeInfo` registry keyed by `TypeId`, field/variant info).
Purpose: kind checks and reflective dispatch without downcasting.

#### usage

`kind_of(&value)` for the kind; match on `value.reflect_ref()` to get a typed
shape trait object.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectRef, box_reflect, kind_of, ReflectKind};

let v = box_reflect(entity_map_str());
assert_eq!(kind_of(v.as_ref()), ReflectKind::Map);
match v.reflect_ref() {
    ReflectRef::Map(map) => assert_eq!(map.reflect_length(), 1),
    other => panic!("expected map, got {:?}", kind_of(v.as_ref())),
}

fn entity_map_str() -> dyn_rt_reflect::EntityMap {
    dyn_rt_reflect::entity_map! { "k" => "v".to_string() }
}
```

## `src/error.rs`

`ReflectError` — the module's closed `#[non_exhaustive]` error enum (manual
`Display`/`Error` + `source`; no thiserror). Every fallible operation in the
module returns it. Variants, with when each occurs:

- `UnsupportedOperation { operation, type_name }` — the operation does not exist for this type/shape (e.g. `reflect_with_inner` on a non-indirection)
- `KeyNotFound { key, type_name }` — the key/field name does not exist in the keyed value
- `IndexOutOfBounds { index, length, type_name }` — sequence index beyond bounds
- `ShapeMismatch { operation, target, source }` — `reflect_apply` between values of different concrete types
- `InnerBorrowFailed { type_name }` — an indirection's inner value could not be borrowed (poisoned `Mutex`, conflicting `RefCell` borrow)
- `InnerNotProvided { type_name }` — an indirection impl did not fire its read callback (implementation bug)
- `UnknownVariant { variant, type_name }` — the enum has no variant with this name
- `DeserializationFailed { message }` — the `adapters::extensions::deser` helpers could not parse the text

#### example(s)

```rust
use dyn_rt_reflect::ReflectError;
use dyn_rt_reflect::{Reflect, as_sequence, box_reflect};

let v = box_reflect(vec![1i64]);
let seq = as_sequence(v.as_ref()).unwrap();
// indexed read past the end is fine (Option), but mutation reports the typed error
let mut v = box_reflect(vec![1i64]);
let err = dyn_rt_reflect::as_sequence_mut(&mut v)
    .unwrap()
    .reflect_delete_index(5)
    .unwrap_err();
assert!(matches!(err, ReflectError::IndexOutOfBounds { index: 5, length: 1, .. }));
```

## `src/adapters/built_in/scalar/` (`primitives.rs`, `unit.rs`)

`Reflect` impls for all primitive numbers, `bool`, `char`, `String`, `()`.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect};

assert_eq!(box_reflect(3u8).reflect_scalar_i64(), Some(3));
assert_eq!(box_reflect(()).reflect_stable_string(), "null"); // unit renders as null
```

## `src/adapters/built_in/sequence/` (`vec.rs`, `array.rs`)

`Reflect`/`ReflectSequence` for `Vec<T>` and `[T; N]`.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_sequence, box_reflect};

let v = box_reflect(vec!["a".to_string(), "b".to_string()]);
let seq = as_sequence(v.as_ref()).unwrap();
assert_eq!(seq.reflect_length(), 2);
let a = box_reflect([1i64, 2, 3]);
assert_eq!(as_sequence(a.as_ref()).unwrap().reflect_length(), 3);
```

## `src/adapters/built_in/map/` (`hash_map.rs`, `btree_map.rs`, `entity_map.rs`)

`Reflect`/`ReflectMap` for `HashMap<K, V>`, `BTreeMap<K, V>`, and `EntityMap`
(the ordered string-keyed map used across dyn-rt — envelope metadata, nbformat
cells). `entity_map.rs` also provides `box_reflect` (erase any `Reflect` value)
and the `entity_map!` macro.

#### usage

Build maps inline with `entity_map! { "k" => v, … }`; erase values with
`box_reflect`; read typed scalars with `get_str`/`get_i64`.

#### example(s)

```rust
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect, entity_map};

let m = entity_map! {
    "name" => "ada".to_string(),
    "age" => 36i64,
};
assert_eq!(m.get_str("name"), Some("ada"));
assert_eq!(m.get_i64("age"), Some(36));
assert_eq!(as_map(&m).unwrap().reflect_length(), 2);
let b: Box<dyn Reflect> = box_reflect(m.clone());
assert_eq!(
    b.reflect_as_any().downcast_ref::<EntityMap>().unwrap().get_str("name"),
    Some("ada")
);
```

## `src/adapters/built_in/enum/option.rs`

`Reflect`/`ReflectEnum` for `Option<T>` (`None`/`Some` as variants).

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_enum, box_reflect};

let some = box_reflect(Some(9i64));
let e = as_enum(some.as_ref()).unwrap();
assert_eq!(e.reflect_active_variant(), "Some");
assert_eq!(
    e.reflect_active_variant_payload().unwrap().reflect_scalar_i64(),
    Some(9)
);
assert_eq!(box_reflect(None::<i64>).reflect_stable_string(), "None");
```

## `src/adapters/built_in/indirection/` (`box.rs`, `shared_ptr.rs`, `mutex.rs`, `ref_cell.rs`)

`Reflect`/`ReflectIndirection` for `Box<T>`, `Rc<T>`/`Arc<T>`, `Mutex<T>`,
`RefCell<T>`. Clone semantics: the clone re-wraps (concrete type stays the
wrapper), while `reflect_as_any`/`reflect_with_inner` reach the inner value.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect, reflect_with_inner};

let m = box_reflect(std::sync::Mutex::new(5i64));
let inner = reflect_with_inner(m.as_ref(), |v| v.reflect_scalar_i64()).unwrap();
assert_eq!(inner, Some(5));
// clone keeps the wrapper type
let c = m.reflect_clone();
assert!(c.reflect_as_any().downcast_ref::<std::sync::Mutex<i64>>().is_some());
```

## `src/adapters/built_in/struct/tuple.rs`

`ReflectStruct` for tuples up to 16 elements (positional field names "0".."n").
See `ReflectTuple` above for an example.

## `src/adapters/built_in/unknown/` (`native.rs`, `fallback.rs`)

`Native` (ADR 0011): wraps any `'static + Send + Sync` value (fn pointers,
handles) as kind `Unknown` so it can sit in reflected trees; `downcast_ref`
recovers it. `fallback.rs`: the default `Reflect` for types without an impl.

#### example(s)

```rust
use dyn_rt_reflect::Reflect;
use dyn_rt_reflect::adapters::built_in::unknown::native::Native;
use dyn_rt_reflect::{ReflectKind, kind_of};

let f = Native::new((|a: i64, b: i64| a + b) as fn(i64, i64) -> i64);
assert_eq!(kind_of(&f), ReflectKind::Unknown);
assert_eq!(f.downcast_ref::<fn(i64, i64) -> i64>().map(|g| g(1, 2)), Some(3));
```

## `src/adapters/extensions/` (`deser.rs`, `serde_json.rs`, `serde_yaml.rs`, `serde_toml.rs`)

Deser helpers behind features `serde-json` / `serde-yaml` / `serde-toml`:
`from_str_by_format(format, raw, native)` and friends parse toml/yaml/json text
into a reflected tree (normalized to `serde_json::Value` when `native=false`).
The format crates are imported only here (ADR 0002/0003).

#### usage

Enable the feature, call `from_str_by_format("toml" | "yaml" | "json", raw,
native)`; then read the tree with the `as_map`/`as_sequence` accessors.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, as_map, box_reflect};
use dyn_rt_reflect::adapters::extensions::deser::from_str_by_format;

let v = from_str_by_format("toml", "name = \"ada\"\nage = 36\n", false).unwrap();
let map = as_map(v.as_ref()).expect("map");
assert_eq!(
    map.reflect_get(&box_reflect("name".to_string()))
        .and_then(|x| x.reflect_scalar_string())
        .as_deref(),
    Some("ada")
);

let j = from_str_by_format("json", "[1, 2, 3]", false).unwrap();
assert_eq!(
    dyn_rt_reflect::as_sequence(j.as_ref()).unwrap().reflect_length(),
    3
);
```

## `../reflect-derive` — derive macros

`dyn-rt-reflect-derive` (re-exported at the crate root): `#[derive(Reflect)]`,
`#[derive(ReflectStruct)]` (`#[reflect(new)]`, field `rename`/`skip`),
`#[derive(ReflectEnum)]`.

#### example(s)

```rust
use dyn_rt_reflect::{ReflectStruct, ReflectEnum, Reflect, ReflectKind, kind_of};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum MaybePoint {
    Point(Point),
    None,
}

let p = Point { x: 1.0, y: 2.0 };
assert_eq!(kind_of(&p), ReflectKind::Struct);
assert!(p.reflect_zero().is_some());
assert_eq!(kind_of(&MaybePoint::None), ReflectKind::Enum);
```

## `src/application.rs`

The primary free functions folks call: kind/display, typed accessors, tree
walks, indirection access.

### `kind_of` / `stable_string`

What: structural kind of a value; its stable string form (signatures/keys).

#### example(s)

```rust
use dyn_rt_reflect::application::{kind_of, stable_string};
use dyn_rt_reflect::{entity_map, ReflectKind};

let m = entity_map! { "a" => 1i64 };
assert_eq!(kind_of(&m), ReflectKind::Map);
assert!(stable_string(&m).contains("a"));
```

### `as_sequence` / `as_map` / `as_struct` / `as_enum` / `as_indirection` / `as_scalar` (+ `_mut` variants)

What: route a `&dyn Reflect` into its shape trait object (`Option`).

#### example(s)

```rust
use dyn_rt_reflect::{as_map, as_sequence, box_reflect, entity_map};

let m = entity_map! { "k" => 1i64 };
assert!(as_map(&m).is_some());
assert!(as_sequence(&m).is_none());
let v = box_reflect(vec![1i64]);
assert!(as_sequence(v.as_ref()).is_some());
```

### `children`

What: one-level walk — the child values of a container/struct.

#### example(s)

```rust
use dyn_rt_reflect::application::children;
use dyn_rt_reflect::entity_map;

let m = entity_map! { "a" => 1i64, "b" => "x".to_string() };
assert_eq!(children(&m).len(), 2);
```

### `reflect_with_inner` / `reflect_with_inner_mut`

What: scoped access to an indirection's inner value (callback style).

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, box_reflect, reflect_with_inner};

let b = box_reflect(Box::new(7i64));
let inner = reflect_with_inner(b.as_ref(), |v| v.reflect_scalar_i64()).unwrap();
assert_eq!(inner, Some(7));
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
