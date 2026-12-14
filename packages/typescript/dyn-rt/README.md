# @dyn-rt/dyn-rt

dyn-rt dynamic runtime — the single publishable TypeScript package facading the
modules under `libs/typescript/` via **subpath exports** (ADR 0003), so
consumers only bundle what they use. The facade is thin (re-exports only);
each module lives in its own workspace package under `@dyn-rt/<module>` with
its own README, tests, and shared conformance fixtures in `libs/testdata/`.

Modules (subpath `@dyn-rt/dyn-rt/<module>` = namespace on the root):

- **data-shape**: `reflect` (runtime reflection over native values), `jsonpath`
  (JSONPath parse/render/registries), `manipulation` (get/set/delete at a
  JSONPath), `metadatamodel` (the metadata-model layer), `markdown` (markdown
  as a mutable mdast tree, micromark + GFM), `uri` / `uri-matcher` (RFC 3986
  parsing + zenoh-style pattern matching)
- **runtime** (`libs/typescript/runtime/`): `md-directive` (URI-tagged fenced
  directives in code cells), `jupyter-protocol` (nbformat v4 + wire protocol
  5.4), `jupyter-server` / `jupyter-client` (the five role ports + composite
  `Server` / `Client` ports with in-process `Default*` adapters),
  `md-uri-router-kernel` (middleware proxy kernel), `fn-kernel` (endpoint fn
  invocation + session ctx), `key-router-kernel` (lookup resolution),
  `manipulation-kernel` (the `manipulation.*` fns), `js-eval-kernel` (plain-`eval` JS endpoint), `stack` (the composed
  runtime, every piece a swappable handle)

```ts
// root namespaces:
import { reflect, jsonpath, manipulation, stack } from "@dyn-rt/dyn-rt";

// or per-module subpaths (tree-shakeable):
import { DynObject } from "@dyn-rt/dyn-rt/manipulation";
import { parsePath, RegexPathTokenizer } from "@dyn-rt/dyn-rt/jsonpath";
import { composeDefaultStack } from "@dyn-rt/dyn-rt/stack";

const obj = DynObject.new({ ID: [101], Name: ["Alice"] });
obj.get("$.Name[*]"); // ["Alice"]
obj.set("$.Name[0]", "Alicia"); // 1

parsePath(new RegexPathTokenizer(), "$.store.book[0].title");

const rt = composeDefaultStack(); // in-process server + client + kernels
rt.client().session(); // "dyn-rt-stack"
```

Each module's README documents its domain/application/adapters layout with
verified examples; the shared conformance fixtures live in `libs/testdata/`
and are consumed by both the Rust and TypeScript ports.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
