# @dyn-rt/key-router-kernel

The **key-router kernel**: answers `dynrt://key-router-kernel/lookup`
directives. The payload declares a lookup `processor` (`hashmap` default,
`jsonpath`, `type`) plus a `key`; the kernel resolves the key through a
`LookupRegistry` into a registered target directive (`ResolvedDirective`), and
injects that directive into the cell — the next hop (usually the
md-uri-router-kernel) routes it. One registry holds hashmap keys, jsonpath
patterns (indexed via `@dyn-rt/jsonpath`'s `JsonPathRegistry`), and type keys.
Port of `libs/rust/runtime/key-router-kernel`.

Features:

- constants: `KERNEL_AUTHORITY = "key-router-kernel"`, `LOOKUP_URI = "dynrt://key-router-kernel/lookup"`, `HASHMAP_PROCESSOR` / `JSONPATH_PROCESSOR` / `TYPE_PROCESSOR`, `ROUTER_SPEC_NAME = "dynrt"`
- `LookupKey` — any JSON value as a registry key (canonical form via reflect
  `stableString` + kind, equality via `areEqual`); `typeKeyOf(value)` maps a
  value to its type key (`i64` / `f64` / `bool` / `string` / `sequence` / `map` / …)
- ports: `LookupRegistry` (canonicalize-before-register, `RegisterMode`
  FailIfExists/Override, per-processor change hooks) and `LookupProcessor`
  (`name()`, `canonicalize`, `lookup`), bundled with `KernelBackend` in the
  composite `KeyRouterKernel`; the lookup flow is `resolveCell(kernel, request, ctx) -> Promise<KernelReply>` (async — ADR 0025)
- lookup helpers: `findLookupDirective` / `isLookup` / `parseLookup` /
  `resolveLookup` / `injectDirective` (mdast splice of the resolved fence after
  the lookup fence)
- adapters: `DefaultLookupRegistry` / `KeyRegistry`, `HashmapLookupProcessor`,
  `JsonpathLookupProcessor` (JsonPathRegistry index), `TypeLookupProcessor`,
  `LookupPayload` (typed directive constructor/destructor: `hashmap(key)`,
  `jsonpath(path)`, `toDirective` / `fromDirective` / `fromCell`), `DefaultKeyRouterKernel`,
  `KeyRouterProvisioner` (`key-router` spec, `dynrt://key-router-kernel/**`),
  `wireRouter` / `registerOn`
- conformance: 5 shared `.ipynb` fixtures in `libs/testdata/key-router-kernel/`

Use cases:

- jsonpath → directive mapping: register `$.refs.add` → the `dynrt://fn-kernel/invoke` fence for `add`; a cell carrying only the lookup fence gets the invoke fence injected and routed
- type-keyed defaults (the `type` processor) and plain hashmap keys in the same registry
- the middleware chain: md-uri-router-kernel routes the lookup cell here; this kernel resolves and injects; the router hops again to the resolved target

## Contents

- [@dyn-rt/key-router-kernel](#dyn-rt-key-router-kernel)
  - [Contents](#contents)
  - [`src/domain/kernel.ts`](#srcdomainkernelts)
  - [`src/domain/processor.ts`](#srcdomainprocessorts)
  - [`src/domain/lookup.ts`](#srcdomainlookupts)
  - [`src/adapters/registry.ts` + `processors.ts`](#srcadaptersregistryts--processorsts)
  - [`src/adapters/directives.ts`](#srcadaptersdirectivests)
  - [`src/adapters/kernel/default.ts` + `mod.ts`](#srcadapterskerneldefaultts--modts)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/kernel.ts`

### Constants, `LookupKey`, `ResolvedDirective`, `KeyRouterKernel` (composite port), `resolveCell`

- `LookupKey` — wraps any JSON value; `stableString()` for display, kind-aware
  `canonical()` as the map key, `equals()` via reflect's `areEqual`
- `ResolvedDirective { format, uri, body }` — `new(format, uri, body)`,
  `info()`, `toDirective()`, `toFence()`
- `KeyRouterKernel extends KernelBackend` — bundles `LookupRegistry` + router
  slot; `resolveCell(kernel, request, ctx)` (async — ADR 0025) runs the flow: parse the cell, find
  the lookup directive, resolve it, inject the resolved directive, forward to
  the router (`dynrt` spec); unknown key/processor produce an in-band error
  broadcast + `status: "error"` reply

#### example(s)

```ts
import { DefaultKeyRouterKernel, KeyRegistry, LookupKey, LookupPayload, ResolvedDirective, JsonpathLookupProcessor, registerNew, newRouterSlot, resolveCell } from "@dyn-rt/key-router-kernel";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

const registry = KeyRegistry.new();
registry.registerProcessor(new JsonpathLookupProcessor());
// register $.refs.add -> the invoke fence for fn "add"
registerNew(registry, "jsonpath", "add", LookupKey.new("$.refs.add"), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", 'fn_name = "add"'));

const kernel = DefaultKeyRouterKernel.withSharedRouter(registry, newRouterSlot());
const cell = LookupPayload.jsonpath("$.refs.add").toFence("toml");
const reply = await resolveCell(kernel, executeRequest(cell, "cell-1", "s-1", "me"), { sessionId: "s-1" });
// the cell sent on to the dynrt router now carries the injected invoke fence
```

## `src/domain/processor.ts`

### `RegisterMode`, `RegistryEntries`, `LookupRegistry` (port), `LookupProcessor` (port)

- `RegisterMode` — `FailIfExists` / `Override`
- `LookupRegistry` — `register(processorType, name, key, directive)`
  (canonicalized first; duplicates per RegisterMode), `lookup(processorType,
key)`, `remove`, `keys`, `len`, plus change hooks fired on every processor
- `LookupProcessor` — `name()`, `canonicalize(key) -> LookupKey`,
  `lookup(entries, key) -> ResolvedDirective | undefined`

## `src/domain/lookup.ts`

`LookupRequest { processor?: string; key: unknown }`,
`findLookupDirective(set)`, `isLookup(directive)`, `parseLookup(directive)`,
`resolveLookup(directive, registry)`, `injectDirective(root, after, resolved)`
(splices a real `code` node after the lookup fence in the mdast tree).

## `src/adapters/registry.ts` + `processors.ts`

### `DefaultLookupRegistry` / `KeyRegistry`

The default `LookupRegistry`: a `Map<canonical, entry>` plus registered
processors; `addProcessor` wires hooks so e.g. the jsonpath processor's index
stays current.

### `HashmapLookupProcessor`, `JsonpathLookupProcessor`, `TypeLookupProcessor`

The three built-in processors. The jsonpath one keeps a
`JsonPathRegistry<LookupKey>` (from `@dyn-rt/jsonpath`) fed by the registry
hooks and resolves via canonical-path lookup.

#### example(s)

````ts
import { KeyRegistry, ResolvedDirective, LookupKey, LookupPayload, JsonpathLookupProcessor, registerNew } from "@dyn-rt/key-router-kernel";

const registry = KeyRegistry.new();
registry.registerProcessor(new JsonpathLookupProcessor());
registerNew(registry, "jsonpath", "add", LookupKey.new("$.refs.add"), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", 'fn_name = "add"'));
registry.lookup("jsonpath", LookupKey.new("$.refs.add"))!.uri; // "dynrt://fn-kernel/invoke"

const payload = LookupPayload.jsonpath("$.refs.add");
payload.processor(); // "jsonpath"
const fence = payload.toFence("toml"); // ```toml dynrt://key-router-kernel/lookup …
const back = LookupPayload.fromCell(fence); // round-trips
back!.toLookupRequest().key; // "$.refs.add"
````

## `src/adapters/directives.ts`

### `LookupPayload`, `lookupOf`, `lookupUri`

Typed lookup-directive construction/destruction: `LookupPayload.hashmap(key)`,
`.jsonpath(path)`, `.new(processor, key)`, `.processor()`, `.toDirective(format)`
/ `.toFence(format)`, `.fromDirective(directive)`, `.fromCell(code)`,
`.toLookupRequest()`.

## `src/adapters/kernel/default.ts` + `mod.ts`

### `DefaultKeyRouterKernel`

`DefaultKeyRouterKernel.new(registry, routerSlot)`; `info` / `handle`
(`resolveCell`) / `interrupt` / `shutdown` + bookkeeping.

### `KeyRouterProvisioner`, `wireRouter`, `registerOn`

`KeyRouterProvisioner` serves the `key-router` kernelspec
(`dynrt://key-router-kernel/**`); `wireRouter(kernel, manager)` wires the
server-side router slot over `dispatchByName`; `registerOn(routerProvisioner,
registry, slot)` registers the spec on e.g. the md-uri-router-kernel's
provisioner.

## `src/error.ts`

`KeyRouterError` — closed vocabulary (class with `kind`), Display messages
verbatim (`lookup parse error: …`, `unknown lookup processor type: '…'`,
`no reference matches key '…'`, …).

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
