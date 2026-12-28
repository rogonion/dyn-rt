# @dyn-rt/manipulation-kernel

The **manipulation kernel** — not a separate backend, but six
`manipulation.*` functions registered into a shared fn-kernel `FnRegistry`
(cells invoke them via `dynrt://fn-kernel/invoke`). The current document lives
in the fn-kernel's session `FnContext` under `DOC_CTX_KEY =
"manipulation.doc"`, defaulting to an empty object. Each fn is implemented over
`@dyn-rt/manipulation` (get / set / delete at a JSONPath). Port of
`libs/rust/runtime/manipulation-kernel`.

Features:

- fn names: `manipulation.get` (`{ path }` → array of all matches, empty = no match), `manipulation.set` (`{ path, value }` → count; value applied as-is, no conversion), `manipulation.delete` (`{ path }` → count), `manipulation.doc.get` / `manipulation.doc.set` (`{ value }` → 1) / `manipulation.doc.reset` (→ whether a document was present); `ALL_MANIPULATION_FNS`, `currentDoc(ctx)`, `DOC_CTX_KEY`
- arguments arrive already resolved by the fn-kernel: a `type = "value"` literal is a native value, a `type = "invocation"` argument is the native value produced by calling another registered fn — so `manipulation.set`'s `value` may be either, and native types reach the document through invocations (e.g. a ctx reader fn)
- `ManipCell` — typed builder for cells carrying manipulation directives (`get` / `set` / `setInvocation` / `delete` / `docGet` / `docSet` / `docSetInvocation` / `docReset` / `toMarkdown`), plus `manipPayloadOf(directive)` and `isManipulationFn(registry, name)`
- conformance: 10 shared `.ipynb` fixtures in `libs/testdata/manipulation-kernel/`

Use cases:

- notebook cells reading/writing the session document at JSONPaths through the fn-kernel
- validators/converters walking documents (they drive these fns; the doc lives in ctx so conversions survive across cells)

## Contents

- [@dyn-rt/manipulation-kernel](#dyn-rt-manipulation-kernel)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/adapters/directives.ts`](#srcadaptersdirectivests)

## `src/domain.ts`

### `FN_*` constants, `ALL_MANIPULATION_FNS`, `DOC_CTX_KEY`, `currentDoc(ctx)`

`currentDoc(ctx)` returns the ctx value under `manipulation.doc`, or `{}` when
unset.

#### example(s)

```ts
import { FnContext } from "@dyn-rt/fn-kernel";
import { currentDoc, DOC_CTX_KEY } from "@dyn-rt/manipulation-kernel";

const ctx = FnContext.new();
currentDoc(ctx); // {}
ctx.set(DOC_CTX_KEY, { a: 1 });
currentDoc(ctx); // { a: 1 }
```

## `src/application.ts`

### `registerManipulation(registry)`

Registers all six `manipulation.*` fns on `registry` (replacing same-named
entries). Call once per shared registry — the dyn-rt stack does this on its
default fn registry so every launched fn-kernel can run them. Errors map to
`FnKernelError` (`argError` for missing args, `fnFailed` wrapping the
manipulation error).

#### example(s)

```ts
import { DefaultFnRegistry, FnContext } from "@dyn-rt/fn-kernel";
import { registerManipulation, FN_DOC_SET, FN_GET, FN_SET } from "@dyn-rt/manipulation-kernel";

const registry = DefaultFnRegistry.new();
registerManipulation(registry);
const ctx = FnContext.new();

registry.call(FN_DOC_SET, { value: { a: { b: 1 } } }, ctx); // 1
registry.call(FN_SET, { path: "$.a.c", value: 42 }, ctx); // 1
registry.call(FN_GET, { path: "$.a.*" }, ctx); // [{ b: 1 }, 42]
```

## `src/adapters/directives.ts`

### `ManipCell`, `manipPayloadOf`, `isManipulationFn`

`ManipCell` builds a code cell's markdown with manipulation invoke directives
(chainable; each method takes the payload format — toml/json/yaml); `toMarkdown()`
renders the fences. `manipPayloadOf(directive)` destructures a manipulation
invoke directive back into `[fnName, InvokePayload]`; `isManipulationFn(registry, name)`
checks registration.

#### example(s)

```ts
import { ManipCell, manipPayloadOf } from "@dyn-rt/manipulation-kernel";

const cell = ManipCell.new()
  .docSet({ users: [{ name: "ada" }] }, "json")
  .get("$.users[*].name", "toml")
  .set("$.users[0].age", 36, "toml");
const md = cell.toMarkdown();
// fences tagged dynrt://fn-kernel/invoke with fn_name = "manipulation.doc.set" etc.

const first = manipPayloadOf(cell.asSlice()[0]!);
first[0]; // "manipulation.doc.set"
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
