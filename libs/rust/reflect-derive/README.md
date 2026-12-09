# dyn-rt-reflect-derive

Proc-macro derives for `dyn-rt-reflect` (re-exported at the reflect crate
root), built on the de-facto proc-macro stack (syn/quote/proc-macro2,
sanctioned by ADR 0005).

Features:

- `#[derive(Reflect)]` — the base root-trait impl
- `#[derive(ReflectStruct)]` — struct shapes: field metadata, name/index
  lookup, iteration, stable string
- `#[derive(ReflectEnum)]` — enum shapes: variant table, active-variant
  payload access
- the `#[reflect(...)]` attribute family: `new`, `name = "…"`, `crate = "…"`,
  field-level `rename = "…"` / `skip`

Use cases:

- make any user struct or enum participate in the runtime-reflection tree
  (kind routing, dynamic clone/downcast, field/variant access, stable-string
  signatures) without hand-writing the impls

This README is the crate's self-contained documentation: one `##` section per
`src/` file (path in the heading), one `###` per public macro/attribute with
usage and executed examples. Every snippet below was executed against the
current code.

## Contents

- [`src/lib.rs`](#srclibrs) — the three derive macros
  - [`derive(Reflect)`](#derive-reflect) · [`derive(ReflectStruct)`](#derive-reflectstruct) · [`derive(ReflectEnum)`](#derive-reflectenum)
- [`src/attrs.rs`](#srcattrsrs) — the `#[reflect(...)]` attribute parsing
  - [`#[reflect(new)]`](#reflectnew) · [`#[reflect(name = "…")]`](#reflectname--ipt) · [`#[reflect(crate = "…")]`](#reflectcrate--ipt) · field-level [`rename` / `skip`](#field-level-rename--skip)
- [`src/base.rs`](#srcbasers) — shared codegen for the base `Reflect` impl
- [`src/struct_derive.rs`](#srcstruct_derivers) — `ReflectStruct` codegen
- [`src/enum_derive.rs`](#srcenum_derivers) — `ReflectEnum` codegen

## `src/lib.rs`

The proc-macro entry points. Each is a `#[proc_macro_derive(..., attributes(reflect))]`
re-exported by `dyn_rt_reflect` as `Reflect`, `ReflectStruct`, `ReflectEnum`.

### `derive(Reflect)`

What it is: the base derive — implements the root `Reflect` trait for the type
(kind `Unknown` unless another derive adds structure). Purpose: make a type
reflect-able at all.

#### usage

`#[derive(Reflect)]` on any struct/enum; combine with `ReflectStruct` /
`ReflectEnum` for the structural impls.

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectKind, kind_of};

#[derive(Reflect, Clone, Debug)]
struct Handle {
    fd: i64,
}

let h = Handle { fd: 3 };
assert_eq!(kind_of(&h), ReflectKind::Unknown);
assert!(h.reflect_clone().reflect_stable_string().contains("Handle"));
```

### `derive(ReflectStruct)`

What it is: implements `Reflect` + `ReflectStruct` for a struct — field
metadata (`FieldInfo`), name/index lookup, iteration, stable string.
Purpose: struct shapes in the reflection tree.

#### usage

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

let u = User { id: vec![1, 2], token: "s".into() };
assert_eq!(kind_of(&u), ReflectKind::Struct);
let st = as_struct(&u).expect("struct");
assert_eq!(st.reflect_field_count(), 1); // token skipped
assert_eq!(st.reflect_field_index("ID"), Some(0)); // renamed field
assert!(u.reflect_zero().is_some()); // #[reflect(new)] gives Default-based zero
assert!(u.reflect_stable_string().contains("ID"));
```

### `derive(ReflectEnum)`

What it is: implements `Reflect` + `ReflectEnum` for an enum — variant table
(`VariantInfo`), active-variant name and payload access. Purpose: enum shapes
in the reflection tree.

#### usage

```rust
use dyn_rt_reflect::{ReflectEnum, Reflect, ReflectKind, as_enum, kind_of};

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum Shape {
    Circle(f64),
    Square(f64),
    Empty,
}

let s = Shape::Circle(1.5);
assert_eq!(kind_of(&s), ReflectKind::Enum);
let e = as_enum(&s).expect("enum");
assert_eq!(e.reflect_active_variant(), "Circle");
assert_eq!(
    e.reflect_active_variant_payload().unwrap().reflect_scalar_f64(),
    Some(1.5)
);
assert_eq!(Shape::Empty.reflect_stable_string(), "Empty");
```

## `src/attrs.rs`

Parses the `#[reflect(...)]` attributes shared by all three derives.

### `#[reflect(new)]`

Container-level. Emits `reflect_zero() = Some(T::reflect_new())` (requires
`Default`) and marks `TypeInfo` as constructible. Use for types that should
support delete-to-zero semantics.

### `#[reflect(name = "…")]`

Container-level. Overrides the type name used in stable strings/errors (NOT
type identity — identity stays `TypeId`-keyed).

### `#[reflect(crate = "…")]`

Container-level. Repoints the generated code at a renamed reflect crate path.

### field-level `rename` / `skip`

- `#[reflect(rename = "ID")]` — the field's declared name in
  `FieldInfo`/lookup/stable-string (see the `ReflectStruct` example above).
- `#[reflect(skip)]` — the field is excluded from fields/count/stable-string
  (e.g. secrets like tokens).

#### example(s)

```rust
use dyn_rt_reflect::{Reflect, ReflectStruct, as_struct};

#[derive(ReflectStruct, Clone, Debug, Default)]
#[reflect(name = "Account")]
struct Account {
    #[reflect(rename = "IBAN")]
    iban: String,
    #[reflect(skip)]
    pin: String,
}

let a = Account { iban: "DE…".into(), pin: "1234".into() };
let st = as_struct(&a).unwrap();
assert_eq!(st.reflect_field_count(), 1);
assert!(st.reflect_field("IBAN").is_some());
assert!(st.reflect_field("pin").is_none());
assert!(a.reflect_stable_string().contains("Account"));
assert!(!a.reflect_stable_string().contains("1234")); // skipped field not rendered
```

## `src/base.rs`

Shared codegen for the base `Reflect` impl emitted by all derives: type name,
kind routing, `reflect_clone`, `reflect_as_any`/`into_any`, `reflect_apply`,
stable-string delegation to `application::stable_string`. No direct user-facing
items — internal support file.

## `src/struct_derive.rs`

Codegen for `ReflectStruct`: builds the `FieldInfo` table (honoring
`rename`/`skip`), field accessors, iteration, and the struct stable string.
Internal support file — its behavior is exercised by the `derive(ReflectStruct)`
examples above.

## `src/enum_derive.rs`

Codegen for `ReflectEnum`: builds the `VariantInfo` table, active-variant
detection, and payload accessors. Internal support file — exercised by the
`derive(ReflectEnum)` examples above.

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
