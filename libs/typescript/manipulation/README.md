# @dyn-rt/manipulation

Get / set / delete / forEach over reflected data at a JSONPath (ADR 0010) —
the dynamic layer's manipulation use cases, port of `libs/rust/manipulation`
(itself a port of go-json's `object` package). **Schema-free**: no conversion
— values are applied as-is, a shape mismatch is a `ReflectApply` error;
conversion/validation of data lives in the runtime kernel stack, not here.

Features:

- `src/domain.ts` — `PathCursor`, the cursor over a parsed path's descent groups/segments
- `src/application/get.ts` — `get(source, segments)`: every match at the path (linear + recursive-descent traversal; key/index/slice/wildcard/union selectors; negative indices; class instances as struct-shaped values)
- `src/application/set.ts` — `set(source, segments, value)`: create-or-update, expanding sequences with zero defaults and creating intermediate containers; returns the count set
- `src/application/delete.ts` — `deleteAt(source, segments)`: parent-side deletion (map key removed, sequence element spliced, class field reset to zero); returns the count deleted
- `src/application/for_each.ts` — `forEach` over the same traversal, early-stop on `false`
- `src/application/are_equal.ts` — structural `areEqual` (+ `areEqualWith` with custom checkers by constructor)
- `src/application/object.ts` — `DynObject`, the stateful entrypoint (`new`/`readOnly`/`owned`, `get`/`set`/`delete`/`forEach` taking a path as text or parsed segments)
- `src/adapters/str.ts` — string-path entry points (`getStr`/`setStr`/`deleteStr`/`forEachStr`), driving jsonpath's regex tokenizer
- `src/error.ts` — `ManipulationError` (`PathSegmentInvalid` / `ValueAtPathSegmentInvalid` / `ReflectApply` carrying the reflect source)

Use cases:

- reading and mutating arbitrary JSON-like trees or class instances by JSONPath — the engine under the metadatamodel's `FieldValue` and the runtime kernels' document manipulation
- walking matches with a callback (`forEach`) for streaming transforms

## Contents

- [@dyn-rt/manipulation](#dyn-rt-manipulation)
  - [Contents](#contents)
  - [Example](#example)
  - [`src/application/get.ts` / `set.ts` / `delete.ts`](#srcapplicationgetts--setts--deletets)
  - [`src/application/object.ts` + `src/adapters/str.ts`](#srcapplicationobjectts--srcadaptersstrts)
  - [`src/domain.ts`, `src/error.ts`, `src/application/for_each.ts`, `are_equal.ts`](#srcdomaints--srcerrorts--srcapplicationfor_eachts--are_equalt)

## Example

```ts
import { DynObject } from "@dyn-rt/manipulation";

const doc = DynObject.new({
  store: {
    book: [
      { title: "a", price: 10 },
      { title: "b", price: 20 },
    ],
  },
});

// get: every match at the path
doc.get("$.store.book[*].title"); // ["a", "b"]
doc.get("$..price"); // [10, 20] — recursive descent

// set: create-or-update, expanding/creating intermediates as needed
doc.set("$.store.book[1].price", 25); // 1
doc.set("$.store.book[0].stock.count", 3); // creates stock: { count: 3 }

// delete: parent-side removal
doc.delete("$.store.book[0].price"); // 1
```

## `src/application/get.ts` / `set.ts` / `delete.ts`

The three pure use cases over a parsed path (`RecursiveDescentSegments` from
`@dyn-rt/jsonpath`). `get` returns all matches (empty array = no match; structural
problems throw `ManipulationError`). `set` applies the value as-is — object
targets via `reflectApply`, scalar slots replaced, mismatched concrete scalar
types are a `ReflectApply` error. `deleteAt` removes map keys, splices
sequence elements (highest index first), zeroes class fields.

## `src/application/object.ts` + `src/adapters/str.ts`

`DynObject` wraps a source (`DynObject.new` mutable, `DynObject.readOnly`,
`DynObject.owned`) and takes paths as text or parsed segments
(`PathInput = string | RecursiveDescentSegment | RecursiveDescentSegments`).
The `adapters/str.ts` functions (`getStr` etc.) are the same use cases with a
string path parsed on the spot via `RegexPathTokenizer`.

## `src/domain.ts`, `src/error.ts`, `src/application/for_each.ts`, `are_equal.ts`

`PathCursor` tracks position during the walk; `ManipulationError` is the one
closed error vocabulary; `forEach` reuses `get`'s traversal with early stop;
`areEqual`/`areEqualWith` provide structural equality with optional custom
checkers keyed by constructor.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
