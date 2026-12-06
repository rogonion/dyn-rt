# dyn-rt-reflect (+ dyn-rt-reflect-derive)

General-purpose runtime reflection over Rust's own types — the go-`reflect` analogue. `Reflect` is the root trait; shape traits (`ReflectStruct`, `ReflectEnum`, `ReflectSequence`, `ReflectMap`, `ReflectTuple`, `ReflectIndirection`, `ReflectScalar`) are implemented for all primitives, `String`, `Vec`/slices, `HashMap`/`BTreeMap`, `Box<T>`, `Option<T>`, tuples up to 16, and the serde value types `serde_json::Value` (feature `serde-json`), `serde_yaml::Value` (feature `serde-yaml`), and `toml::Value` (feature `serde-toml`). Derive macros (`ReflectStruct`, `ReflectEnum`, `Reflect`) for user types. Usable independently; facade: `dyn_rt::reflect`.

```rust
use dyn_rt::reflect::{ReflectStruct, kind_of};

#[derive(ReflectStruct, Clone, Debug, Default, PartialEq)]
#[reflect(new)]
struct User {
    #[reflect(rename = "ID")]
    id: Vec<i64>,
    #[reflect(skip)]
    session_token: String,
}

let user = User { id: vec![1], session_token: "s".into() };
assert_eq!(kind_of(&user), dyn_rt::reflect::ReflectKind::Struct);
assert!(user.reflect_zero().is_some()); // #[reflect(new)]
assert!(user.reflect_stable_string().contains("ID:[1]")); // TypeName#{field:v,...}
```

`reflect_stable_string` is a required `Reflect` method: every participant provides a stable string form (derive emits the generic recursive renderer `application::stable_string`; manual impls delegate to it). Used for signatures/keys (metadatamodel groupindex) and display.

## Layout

`src/adapters/` is split by what each file implements: `built_in/<shape>/<type>.rs`
(scalar, sequence, map, enum, indirection, struct, unknown — shared declarative
macros in each category `mod.rs`; the erasure-boundary helpers `into_t`/`cloned_t`
stay in the root `mod.rs`) and `extensions/` for the feature-gated serde value
adapters (`serde_json`/`serde_yaml`/`toml`). `tests/adapters/` mirrors the tree.

Clone invariant: `reflect_clone` preserves the concrete type, so `Box<dyn Reflect>`
re-wraps on clone/into-any (containers of trait objects like `Vec<Box<dyn Reflect>>`
clone element-wise and never panic), while `reflect_as_any` stays transparent —
`downcast_ref::<T>()` reaches through a box to the inner value.

## Native — values with no `Reflect` impl

`Native` (ADR 0011) wraps any `'static + Send + Sync` value as `Arc<dyn Any + Send + Sync>` with kind `Unknown`, so functions/handles/etc. can sit in reflected trees:

```rust
use dyn_rt::reflect::adapters::built_in::unknown::native::Native;
use dyn_rt::reflect::{Reflect, ReflectKind, kind_of};

let f = Native::new((|a: i64, b: i64| a + b) as fn(i64, i64) -> i64);
assert_eq!(kind_of(&f), ReflectKind::Unknown);
assert_eq!(f.downcast_ref::<fn(i64, i64) -> i64>().map(|g| g(1, 2)), Some(3));
```

Full examples (derive, enums, `Box`/`Option`/`HashMap`/tuple nesting, `Native`): <https://github.com/rogonion/dyn-rt/blob/main/docs/examples/rust/reflect.md>

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
