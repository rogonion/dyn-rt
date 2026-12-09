# dyn-rt-reflect (+ dyn-rt-reflect-derive)

General-purpose runtime reflection over Rust's own types — the go-`reflect`
analogue. `Reflect` is the root trait; the shape traits (`ReflectScalar`,
`ReflectSequence`, `ReflectMap`, `ReflectStruct`, `ReflectEnum`,
`ReflectTuple`, `ReflectIndirection`) are implemented for all primitives,
`String`, `Vec`/arrays, `HashMap`/`BTreeMap`/`EntityMap`, `Box`/`Rc`/`Arc`/
`Mutex`/`RefCell`, `Option`, tuples up to 16, and the serde value types
(features `serde-json`/`serde-yaml`/`serde-toml`). Derive macros
(`Reflect`, `ReflectStruct`, `ReflectEnum` from `dyn-rt-reflect-derive`,
re-exported at the crate root) cover user types. Usable independently.

Examples are organized by layer — **domain, adapters, application** — and each
section is headed by its `src/` file path, mirroring the tree; `tests/` mirrors
the same tree. Every snippet below was executed against the current code.

## domain

### `src/domain.rs` — the `Reflect` trait and the shape traits

`Reflect` (root): `reflect_clone` (deep, concrete-type-preserving),
`reflect_as_any`/`_mut`/`reflect_into_any` (the erasure boundary),
`reflect_apply` (structural in-place write), `reflect_zero`,
`reflect_stable_string`, `reflect_kind`, `reflect_type_info`, and
`reflect_ref`/`reflect_ref_mut` routing into `ReflectRef`. The shape traits
(`ReflectScalar`/`Sequence`/`Map`/`Struct`/`Enum`/`Tuple`/`Indirection`) add
the per-kind accessors (`reflect_scalar_i64`, `reflect_iter`, `reflect_get`,
`reflect_iter_fields`, `reflect_get_inner`, …); `ReflectKind`/`ReflectRef`/
`TypeInfo` are the kind/routing/registry types.

```rust
use dyn_rt_reflect::{Reflect, ReflectKind, box_reflect, kind_of};

let boxed = box_reflect(vec![1i64, 2, 3]);
assert_eq!(kind_of(boxed.as_ref()), ReflectKind::Sequence);
// deep clone preserves the concrete type behind the trait object
let cloned = boxed.reflect_clone();
assert_eq!(cloned.reflect_stable_string(), boxed.reflect_stable_string());
// downcast reaches through the erasure boundary
assert_eq!(
    boxed.reflect_as_any().downcast_ref::<Vec<i64>>(),
    Some(&vec![1, 2, 3])
);
```

### `src/error.rs` — `ReflectError`

Closed `#[non_exhaustive]` error enum for the module. Declaration only — no
example.

## adapters

### `src/adapters/built_in/scalar/` — primitives, `String`, `()`

```rust
use dyn_rt_reflect::{Reflect, box_reflect};

assert_eq!(box_reflect(42i64).reflect_scalar_i64(), Some(42));
assert_eq!(box_reflect(2.5f64).reflect_scalar_f64(), Some(2.5));
assert_eq!(box_reflect(true).reflect_scalar_bool(), Some(true));
assert_eq!(
    box_reflect("hi".to_string()).reflect_scalar_string().as_deref(),
    Some("hi")
);
```

### `src/adapters/built_in/sequence/` — `Vec<T>`, `[T; N]`

`Vec<Box<dyn Reflect>>` clones element-wise (never panics — the clone
invariant), unlike downcasting a homogeneous `Vec<T>`.

```rust
use dyn_rt_reflect::{Reflect, as_sequence, box_reflect};

let v = box_reflect(vec![
    box_reflect(1i64) as Box<dyn Reflect>,
    box_reflect(2i64) as Box<dyn Reflect>,
]);
let seq = as_sequence(v.as_ref()).expect("sequence");
assert_eq!(seq.reflect_length(), 2);
let items: Vec<String> = seq
    .reflect_iter()
    .map(|item| item.reflect_stable_string())
    .collect();
assert_eq!(items, ["1", "2"]);
// element-wise deep clone of the trait-object vec
let cloned = v.reflect_clone();
assert_eq!(cloned.reflect_stable_string(), v.reflect_stable_string());
```

### `src/adapters/built_in/map/` — `HashMap`, `BTreeMap`, `EntityMap`

`EntityMap` is the string-keyed ordered map used across dyn-rt (envelope
metadata, nbformat cells); `box_reflect` erases any `Reflect` value;
`entity_map!` builds one inline.

```rust
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect, entity_map};

let m = entity_map! {
    "name" => "ada".to_string(),
    "age" => 36i64,
};
assert_eq!(m.get_str("name"), Some("ada"));
assert_eq!(m.get_i64("age"), Some(36));
let map = as_map(&m).expect("map");
assert_eq!(map.reflect_length(), 2);
// box_reflect erases the value; downcast recovers it
let b: Box<dyn Reflect> = box_reflect(m.clone());
let back = b.reflect_as_any().downcast_ref::<EntityMap>().expect("EntityMap");
assert_eq!(back.get_str("name"), Some("ada"));
```

### `src/adapters/built_in/enum/` — `Option<T>`, plus `ReflectEnum` for user enums

```rust
use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectKind, kind_of};

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum Shape {
    Circle(f64),
    Square(f64),
}

let s = Shape::Circle(1.5);
assert_eq!(kind_of(&s), ReflectKind::Enum);
assert_eq!(s.reflect_stable_string(), "Circle(1.5)");
```

### `src/adapters/built_in/indirection/` — `Box<T>`, `Rc`/`Arc`, `Mutex<T>`, `RefCell<T>`

Indirection types stay transparent: `reflect_as_any` reaches the inner value,
and `application::reflect_with_inner` gives scoped access to it.

```rust
use dyn_rt_reflect::{Reflect, box_reflect, reflect_with_inner};

let b = box_reflect(Box::new(7i64));
// the erasure boundary downcasts to the concrete wrapped type
assert_eq!(
    b.reflect_as_any().downcast_ref::<Box<i64>>().map(|b| **b),
    Some(7)
);
// reflect_with_inner runs a closure on the inner value (i64 here)
let inner = reflect_with_inner(b.as_ref(), |v| v.reflect_scalar_i64()).unwrap();
assert_eq!(inner, Some(7));
```

### `src/adapters/built_in/struct/` — tuples up to 16, plus `ReflectStruct` for user structs

```rust
use dyn_rt_reflect::{ReflectStruct, Reflect, ReflectKind, as_struct, kind_of};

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
assert!(u.reflect_zero().is_some()); // #[reflect(new)]
let st = as_struct(&u).expect("struct");
assert_eq!(st.reflect_field_count(), 1); // token is skipped
assert_eq!(st.reflect_field_index("ID"), Some(0)); // renamed field is found by its new name
assert!(st.reflect_field("id").is_none());
```

### `src/adapters/built_in/unknown/` — `Native`: values with no `Reflect` impl

`Native` (ADR 0011) wraps any `'static + Send + Sync` value (fn pointers,
handles, …) as kind `Unknown` so it can sit in reflected trees.

```rust
use dyn_rt_reflect::Reflect;
use dyn_rt_reflect::adapters::built_in::unknown::native::Native;
use dyn_rt_reflect::{ReflectKind, kind_of};

let f = Native::new((|a: i64, b: i64| a + b) as fn(i64, i64) -> i64);
assert_eq!(kind_of(&f), ReflectKind::Unknown);
assert_eq!(f.downcast_ref::<fn(i64, i64) -> i64>().map(|g| g(1, 2)), Some(3));
```

### `src/adapters/extensions/` — deser helpers (features `serde-json` / `serde-yaml` / `serde-toml`)

`from_str_by_format(format, raw, native)` parses toml/yaml/json text into a
reflected tree (normalized to `serde_json::Value` when `native=false`); the
format crates are imported only in this directory, behind the features
(ADR 0002/0003).

```rust
use dyn_rt_reflect::{Reflect, as_map, box_reflect};
use dyn_rt_reflect::adapters::extensions::deser::from_str_by_format;

let v = from_str_by_format("toml", "name = \"ada\"\nage = 36\n", false).unwrap();
let map = as_map(v.as_ref()).expect("map");
let name = map
    .reflect_get(&box_reflect("name".to_string()))
    .and_then(|x| x.reflect_scalar_string());
assert_eq!(name.as_deref(), Some("ada"));
```

## application

### `src/application.rs` — `kind_of`, `stable_string`, `children`, the `as_*` accessors, `reflect_with_inner(_mut)`

The free functions are the everyday query surface: `kind_of`/`stable_string`
for kind and display, `as_sequence`/`as_map`/`as_struct`/… for typed access,
`children` for a one-level walk, `reflect_with_inner` for indirection access.

```rust
use dyn_rt_reflect::application::{children, kind_of, stable_string};
use dyn_rt_reflect::{entity_map, ReflectKind};

let m = entity_map! {
    "a" => 1i64,
    "b" => "x".to_string(),
};
assert_eq!(kind_of(&m), ReflectKind::Map);
assert_eq!(children(&m).len(), 2); // the two values
assert!(stable_string(&m).contains("a"));
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
