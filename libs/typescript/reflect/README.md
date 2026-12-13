# @dyn-rt/reflect

Runtime reflection over native JS/TS values — the foundation every other
dyn-rt module builds on (ADR 0010). Port of `libs/rust/reflect`. TypeScript
has runtime introspection, so the Rust trait system collapses into kind
routing over plain values: no trait machinery, no boxing (values are already
references, so "indirection" has no TS analogue and clone/apply delegate
directly). This module also absorbs the old `@dyn-rt/shared` (ADR 0016): kind
discrimination and the JSON value model live in `domain.ts`.

Features:

- `domain.ts` — runtime kind discrimination (`kindOf`, `ValueKind`), the JSON value model (`JsonValue`/`JsonObject`, `jsonTypeName`), reflect routing (`reflectRef` → `ReflectKind`), display labels (`reflectTypeName`) and type identity (`typeIdentityOf` = the constructor, the TS analogue of `TypeId`; `typeKeyOf` for the key-router `type` processor)
- `application.ts` — whole-value operations: `reflectClone` (deep, prototype-preserving, sequences clone element-wise), `reflectZero`, `reflectApply` (structural in-place copy), `stableString` (deterministic rendering), `areEqual` (deep equality), `children`, plus the per-kind accessors re-exported
- `adapters/built_in/` — one file per type category: `scalar.ts`, `sequence.ts`, `map.ts` (a plain object IS the EntityMap), `struct.ts` (class instances), `enum.ts` (TS enum objects), `indirection.ts` (documented: no TS analogue), `unknown.ts` (Date/Map/Set/RegExp/functions)
- `adapters/extensions/deser.ts` — parse JSON/YAML/TOML text into a reflect-able value tree (`fromJsonStr` / `fromYamlStr` / `fromTomlStr` / `fromStrByFormat`, with a `native` flag for YAML/TOML)
- `error.ts` — `ReflectError`, a class with a `kind` discriminant mirroring the Rust `#[non_exhaustive]` enum

Use cases:

- traversing/manipulating arbitrary JSON-like data plus class instances uniformly (manipulation's `DynObject` is built on this)
- deep-cloning documents, computing stable signatures (`stableString` powers the metadatamodel group index), structural equality in tests
- parsing directive bodies (toml/json/yaml code fences) into value trees in the runtime kernels

## Contents

- [@dyn-rt/reflect](#dyn-rt-reflect)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/error.ts`](#srcerrorts)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/adapters/built_in/`](#srcadaptersbuilt_in)
  - [`src/adapters/extensions/deser.ts`](#srcadaptersextensionsdeserts)
  - [`src/index.ts`](#srcindexts)

## `src/domain.ts`

Kind discrimination and routing. `kindOf(value)` classifies every runtime
value (`null`, `undefined`, `boolean`, `number`, `bigint`, `string`,
`symbol`, `function`, `array`, `date`, `plain-object`, `class-instance`);
`reflectRef(value)` maps that to the structural `ReflectKind`
(`Scalar`/`Sequence`/`Map`/`Class`/`Unknown` — `Enum`/`Indirection` exist in
the union for Rust parity but are never returned in TS).

### Example

```ts
import { kindOf, reflectRef, reflectTypeName, typeKeyOf, typeIdentityOf } from "@dyn-rt/reflect";

class User {
  ID = 0;
  Name = "";
}

kindOf({ a: 1 }); // "plain-object"
reflectRef([1, 2]); // "Sequence"
reflectRef(new User()); // "Class"
reflectRef(new Map()); // "Unknown" (built-in, opaque)
reflectTypeName(new User()); // "User" — display only, never an identity
typeKeyOf([]); // "sequence" — key-router `type` processor key
typeIdentityOf(new User()) === User; // true — the TS analogue of TypeId
```

## `src/error.ts`

`ReflectError` with a `kind` discriminant and static constructors mirroring
the Rust variants: `unsupportedOperation`, `keyNotFound`, `indexOutOfBounds`,
`shapeMismatch` (from `reflectApply`), `innerBorrowFailed` /
`innerNotProvided` / `unknownVariant` (kept for parity), `deserializationFailed`
(from the deser helpers).

## `src/application.ts`

The whole-value operations, dispatched on `reflectRef` to the built-in
adapters, plus re-exports of the per-kind accessors (`asSequence`/`seq*`,
`asMap`/`map*`, `asClass`/`class*`, `scalar*`).

### Example

```ts
import { reflectClone, reflectZero, reflectApply, stableString, areEqual } from "@dyn-rt/reflect";

class User {
  ID = 0;
  Name = "";
}
const amy = new User();
amy.ID = 1;
amy.Name = "amy";

const copy = reflectClone(amy); // same prototype, deep-cloned fields
copy instanceof User; // true

reflectZero(amy); // User { ID: 0, Name: "" }
reflectApply(amy, { ID: 9, Name: "bob" }); // in-place: amy.ID === 9

stableString({ b: 2, a: [1] }); // "{b:2,a:[1]}"
stableString(amy); // "User#{ID:9,Name:bob}"
areEqual([1, { a: 2 }], [1, { a: 2 }]); // true
```

## `src/adapters/built_in/`

One file per type category, holding the kind-specific ops the application
dispatches to: `scalar.ts` (primitive accessors, zero, stable form),
`sequence.ts` (array accessors; clone is element-wise through each element's
own clone — the `JsonSeq` semantics), `map.ts` (plain-object accessors; a
plain object IS the EntityMap, insertion-ordered), `struct.ts` (class
instances: own enumerable keys are fields, prototype kept on clone),
`enum.ts` (`isTsEnumObject` detects compiled numeric TS enums),
`indirection.ts` (documents that TS has no pointer wrappers — delegation to
the inner value is automatic), `unknown.ts` (Date/Map/Set/RegExp clone and
stable forms; everything else renders as its type name).

## `src/adapters/extensions/deser.ts`

Format deserialization into reflect-able trees (the only place format
libraries are imported, ADR 0002). YAML/TOML take a `native` flag:
`native == false` normalizes to the JSON-shaped tree; `native == true` keeps
the format's own scalars (YAML 1.1 timestamps / TOML datetimes stay real
`Date`s).

### Example

```ts
import { adapters } from "@dyn-rt/reflect";

adapters.extensions.fromJsonStr('{"a": [1, 2]}'); // { a: [1, 2] }
adapters.extensions.fromTomlStr("a = 1\n", false); // { a: 1 } (JSON tree)
const native = adapters.extensions.fromTomlStr("t = 2024-01-02T03:04:05Z\n", true) as { t: unknown };
native.t instanceof Date; // true
```

## `src/index.ts`

Re-exports `domain`, `error`, `application`, and the `adapters` namespace.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
