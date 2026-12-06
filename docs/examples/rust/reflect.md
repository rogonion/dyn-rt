# Examples — `reflect` (Rust)

Module crate: `dyn-rt-reflect` + `dyn-rt-reflect-derive` (`libs/rust/reflect`),
facade `dyn_rt::reflect`. Feature `reflect` (in `default`). General-purpose
runtime reflection — usable on its own, independent of the other modules.

## Kind and children of any value

```rust
use dyn_rt::reflect::{children, kind_of};

println!("{:?}", kind_of(&vec![1i64, 2, 3])); // Sequence
assert_eq!(children(&vec![1i64, 2, 3]).len(), 3);
```

`kind_of` returns a `ReflectKind`: `Scalar`, `Sequence`, `Map`, `Struct`,
`Enum`, `Tuple`, `Indirection`, `Unknown`. Built-in adapters cover all
primitive scalars, `String`, `()`, `Vec`/slices, `HashMap`/`BTreeMap`,
`Box<T>`, `Option<T>`, tuples up to 16, and `serde_json::Value` (feature `serde-json`),
`serde_yaml::Value` (feature `serde-yaml`), and `toml::Value` (feature `serde-toml`).
They live in `src/adapters/built_in/<shape>/<type>.rs` (one file per type;
e.g. `built_in/sequence/vec.rs`, `built_in/map/hash_map.rs`,
`built_in/indirection/box.rs`), with the serde value types under
`src/adapters/extensions/` behind their features.

## Deriving reflection for a struct

```rust
use dyn_rt::reflect::{ReflectStruct, as_struct, kind_of};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)] // enables reflect_zero(): a fresh default instance
struct User {
    #[reflect(rename = "ID")]   // exposed under this name (e.g. in paths/schemas)
    id: Vec<i64>,
    #[reflect(rename = "Name")]
    name: Vec<String>,
    #[reflect(skip)]           // not visible to reflection
    session_token: String,
}

let user = User { id: vec![1], name: vec!["Alice".to_string()], session_token: "s".into() };
assert_eq!(kind_of(&user), dyn_rt::reflect::ReflectKind::Struct);

let s = as_struct(&user).unwrap();
assert_eq!(s.reflect_field_infos().len(), 2);           // `session_token` is skipped
println!("{:?}", s.reflect_field("Name").map(kind_of)); // Some(Sequence)
```

Derive attributes: `#[reflect(name = "...")]` (display label only — never
compare names; identity is `TypeId`), `#[reflect(new)]`, field-level
`rename` / `skip`.

## Deriving reflection for an enum

```rust
use dyn_rt::reflect::{ReflectEnum, kind_of};

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum Shape {
    Circle(f64),
    #[reflect(rename = "square")]
    Square { side: f64 }, // struct variant: named inline fields
    Empty,
}

let shape = Shape::Square { side: 2.0 };
assert_eq!(kind_of(&shape), dyn_rt::reflect::ReflectKind::Enum);
```

`Reflect` alone (no shape trait) marks a type as participating with kind
`Unknown` — for types you never intend to introspect.

## Clone, zero, downcast

```rust
use dyn_rt::reflect::{Reflect, kind_of};

let user = /* ... */;
let cloned = user.reflect_clone();          // deep clone, Box<dyn Reflect>
assert_eq!(kind_of(cloned.as_ref()), kind_of(&user));
let zero = user.reflect_zero();             // Some when #[reflect(new)]
assert!(zero.is_some());
let any = user.reflect_as_any();            // &dyn Any
assert!(any.downcast_ref::<User>().is_some());
```

Clone preserves the concrete type (containers clone their children through each
child's own `reflect_clone`). `Box<dyn Reflect>` — the universal value slot —
keeps its box layer on clone/into-any, so trait-object containers like
`Vec<Box<dyn Reflect>>` clone safely; `reflect_as_any` stays transparent, so
`downcast_ref::<T>()` still reaches through the box:

```rust
use dyn_rt::reflect::{Reflect, box_reflect};

let row: Vec<Box<dyn Reflect>> = vec![box_reflect(1i64), box_reflect("x".to_string())];
let cloned = row.reflect_clone();           // element-wise, no panic
assert_eq!(cloned.reflect_stable_string(), "[1|x]");
assert!(row[0].reflect_as_any().downcast_ref::<i64>().is_some()); // transparent read
```

## Native — carrying values whose type has no `Reflect` impl (ADR 0011)

`Native` wraps any `'static + Send + Sync` value as `Arc<dyn Any + Send + Sync>`
and routes to the `Unknown` kind, so functions, handles, connections, etc. can
sit inside reflected trees (e.g. runner entities) without implementing
`Reflect`. Identity via `TypeId` / type name; payload via downcast; clone is a
cheap `Arc` clone.

```rust
use std::collections::HashMap;
use std::sync::Arc;
use dyn_rt::reflect::{Reflect, ReflectKind, adapters::built_in::unknown::native::Native, as_map, kind_of};

// any 'static + Send + Sync value — no Reflect impl needed
let n = Native::new(42i64);
assert_eq!(kind_of(&n), ReflectKind::Unknown);
assert_eq!(n.reflect_type_name(), "i64");
assert_eq!(n.downcast_ref::<i64>(), Some(&42));

// functions: fn pointers directly, closures as Arc<dyn Fn>
fn add(a: i64, b: i64) -> i64 { a + b }
let f = Native::new(add as fn(i64, i64) -> i64);
assert_eq!(f.downcast_ref::<fn(i64, i64) -> i64>().map(|g| g(1, 2)), Some(3));
let c = Native::new(Arc::new(|| 7i64) as Arc<dyn Fn() -> i64 + Send + Sync>);
assert_eq!(c.downcast_ref::<Arc<dyn Fn() -> i64 + Send + Sync>>().map(|g| g()), Some(7));

// clone shares the payload allocation
let cloned = n.reflect_clone();
let cloned_native = cloned.as_ref().reflect_as_any().downcast_ref::<Native>().unwrap();
assert!(n.ptr_eq(cloned_native));

// inside a reflected map (the runner's entity shape)
let mut entity: HashMap<String, Box<dyn Reflect>> = HashMap::new();
entity.insert("compute".to_string(), Box::new(f));
entity.insert("answer".to_string(), Box::new(Native::new(42i64)));
assert_eq!(kind_of(&entity), ReflectKind::Map);
let m = as_map(&entity).unwrap();
let v = m.reflect_get(&String::from("answer")).unwrap();
assert_eq!(kind_of(v), ReflectKind::Unknown);
let payload = v.reflect_as_any().downcast_ref::<Native>().and_then(|n| n.downcast_ref::<i64>());
assert_eq!(payload, Some(&42));
```

(TS needs no equivalent: `unknown` is already literally any value.)

## Complex nested shapes (smart pointers, maps, tuples)

Reflection and manipulation transparently see through `Box`/`Option`:

```rust
use std::collections::HashMap;
use dyn_rt::manipulation::DynObject;
use dyn_rt::reflect::{ReflectStruct, kind_of};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
struct Address {
    #[reflect(rename = "City")]
    city: Vec<String>,
}

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
struct Complex {
    #[reflect(rename = "Meta")]
    meta: Box<Option<HashMap<String, Vec<(i64, String)>>>>,
    #[reflect(rename = "Maybe")]
    maybe: Option<Box<Address>>,
}

let mut c = Complex {
    meta: Box::new(Some(HashMap::from([(
        "k1".to_string(),
        vec![(1i64, "one".to_string()), (2, "two".to_string())],
    )]))),
    maybe: Some(Box::new(Address { city: vec!["Nairobi".to_string()] })),
};

let mut obj = DynObject::new(&mut c);
// map key, then sequence index, then tuple element:
let tup = obj.get("$.Meta['k1'][0][1]").unwrap();   // 1 value (the String "one")
// through Option<Box<Address>>:
let city = obj.get("$.Maybe.City[0]").unwrap();     // 1 value
let n = obj.set("$.Maybe.City[0]", &String::from("Mombasa")).unwrap();
assert_eq!(n, 1);
// c.maybe is now Some(Address { city: ["Mombasa"] })
```
