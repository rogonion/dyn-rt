# @dyn-rt/fn-kernel

The **endpoint fn-kernel** (ADR 0018/0022 — it executes, it never routes): a
`KernelBackend` that processes every directive addressed to
`dynrt://fn-kernel/*` in a routed code cell — `/invoke` calls a registered
function, `/ctx/<op>` reads/writes the shared session `FnContext`. The
directive grammar is language-neutral (absolute-URI-tagged fenced blocks), so
the same markdown and `.ipynb` testdata drive any language's fn-kernel port.
Port of `libs/rust/runtime/fn-kernel`.

Features:

- op URIs: `dynrt://fn-kernel/invoke` (payload toml primary, json/yaml secondary, with `fn_name` + an `arguments` table of `type = "value"` literals or `type = "invocation"` nested calls) and `dynrt://fn-kernel/ctx/{get,set,delete,keys,reset}`
- ports: `FnRegistry` (the shared `name -> RegisteredFn` registry role — override-able; default `DefaultFnRegistry`) and the composite `FnKernel extends KernelBackend` bundling registry + `FnContext` + the execute flow (`executeCell`)
- `FnContext` — shared session store (string-keyed native values; `clone()` shares the store), also drivable via the ctx directives — one implementation, two surfaces (in-program and directive-driven)
- directive helpers for strong typing instead of raw strings: `InvokePayload` (`argValue` / `argInvocation` / `toDirective` / `fromDirective` / `fromCell`), `CtxPayload` (get/set/delete/keys/reset), `FnCell`, `typedDirectives`
- wire format is text by necessity; once parsed, arguments, ctx values and results are native values (`unknown`)
- adapters: `DefaultFnKernel`, `FnKernelProvisioner` (`FN_SPEC_NAME = "fn"`, `FN_URI_PATTERN = "dynrt://fn-kernel/**"`), `registerOn(router, registry, ctx)` to register the fn spec on a router provisioner
- conformance: 7 shared `.ipynb` fixtures in `libs/testdata/fn-kernel/`

Use cases:

- a notebook cell invoking program functions by name with typed args (nested invocations allowed)
- shared session state across cells via ctx directives (validators/converters stash values here)
- the endpoint leaf the md-uri-router-kernel routes `dynrt://fn-kernel/**` cells to

## Contents

- [@dyn-rt/fn-kernel](#dyn-rt-fn-kernel)
  - [Contents](#contents)
  - [`src/domain/kernel.ts`](#srcdomainkernelts)
  - [`src/domain/ctx.ts`](#srcdomainctxts)
  - [`src/domain/invoke.ts`](#srcdomaininvokets)
  - [`src/adapters/registry.ts`](#srcadaptersregistryts)
  - [`src/adapters/directives.ts`](#srcadaptersdirectivests)
  - [`src/adapters/kernel/default.ts` + `mod.ts`](#srcadapterskerneldefaultts--modts)
  - [`src/error.ts`](#srcerrorts)

## `src/domain/kernel.ts`

### Constants, `InvokeSpec`, `RegisteredFn`, `FnRegistry` (port), `FnKernel` (composite port), `executeCell`

- constants: `KERNEL_AUTHORITY = "fn-kernel"`, `INVOKE_URI`, `CTX_URI_PREFIX`, `CTX_OPS`, `ARG_TYPE_VALUE` / `ARG_TYPE_INVOCATION`
- `RegisteredFn = (args: Record<string, unknown>, ctx: FnContext) => unknown` — throws `FnKernelError`
- `FnRegistry`: `register(name, fn)` (true when replaced), `remove`, `snapshot()`, `mergeInto(registry, other)`, `call(name, args, ctx)`, `contains`, `names()` (sorted), `len`, `isEmpty`; free `registerFn(registry, name, fn)`
- `FnKernel extends KernelBackend`: `registry()`, `ctx()`, plus `defaultRunCtxOp` / `defaultRunCtxOpFields` free functions and `executeCell(kernel, request, ctx, executionCount) -> Promise<KernelReply>` — the whole execute flow (async via the `KernelBackend` seam, ADR 0025; the registry itself stays sync): parse the cell, run each `dynrt://fn-kernel/*` directive (invoke → resolve args → call → `execute_result` broadcast; ctx op → `runCtxOp` → result broadcast), reply `execute_reply` with status ok/error

#### example(s)

````ts
import { DefaultFnKernel, DefaultFnRegistry, FnContext, executeCell, registerFn } from "@dyn-rt/fn-kernel";
import { executeRequest } from "@dyn-rt/jupyter-protocol";

const registry = DefaultFnRegistry.new();
registerFn(registry, "add", (args) => (args.a as number) + (args.b as number));
registerFn(registry, "double", (args, ctx) => (args.x as number) * 2);

const kernel = DefaultFnKernel.new(registry, FnContext.new());
const reply = await executeCell(
  kernel,
  executeRequest(
    '```toml dynrt://fn-kernel/invoke\nfn_name = "add"\n[arguments.a]\ntype = "value"\nvalue = 2\n[arguments.b]\ntype = "invocation"\nfn_name = "double"\n[arguments.b.arguments.x]\ntype = "value"\nvalue = 21\n```\n',
    "cell-1",
    "s-1",
    "me",
  ),
  { sessionId: "s-1" },
  1,
);
reply.reply!.envelope.header.msgType; // "execute_reply"
reply.broadcasts.map((b) => b.envelope.header.msgType); // ["execute_result"]
````

## `src/domain/ctx.ts`

### `FnContext`

The shared session context: a string-keyed store of native values with
`get` / `set` / `delete` / `keys()` (sorted) / `reset()` / `len` / `isEmpty`.
`clone()` returns a wrapper over the SAME store, so all kernel instances built
from one context see the same state — the same methods back the
`dynrt://fn-kernel/ctx/*` directives.

#### example(s)

```ts
import { FnContext } from "@dyn-rt/fn-kernel";

const ctx = FnContext.new();
const shared = ctx.clone();
ctx.set("answer", 42);
shared.get("answer"); // 42 — same store
shared.keys(); // ["answer"]
shared.delete("answer"); // true
ctx.isEmpty(); // true
```

## `src/domain/invoke.ts`

The invoke model: `findOurDirective(set)` (first directive under the fn-kernel
authority), `opPath` / `isInvokePath` / `ctxOp`, `parseInvoke(directive) ->
InvokeSpec`, `parseSnippet(format, payload)`, `resolveArguments` /
`resolveInvoke` (value vs invocation args, recursive), `toNative`, and the
`executeResultMsg` / `errorMsg` broadcast builders.

## `src/adapters/registry.ts`

### `DefaultFnRegistry`

The default in-memory `FnRegistry` (Map store), plus `argI64(args, key)` /
`strValue(s)` helpers.

#### example(s)

```ts
import { DefaultFnRegistry, registerFn, argI64 } from "@dyn-rt/fn-kernel";
import { FnContext } from "@dyn-rt/fn-kernel";

const registry = DefaultFnRegistry.new();
registerFn(registry, "add", (args, ctx) => argI64(args, "a") + argI64(args, "b"));
registry.call("add", { a: 2, b: 40 }, FnContext.new()); // 42
registry.names(); // ["add"]
```

## `src/adapters/directives.ts`

Strongly-typed directive construction/destruction (instead of raw strings):
`invokeUri()`, `ctxUri(op)`, `CtxOp` const+union, `CtxPayload`
(`CtxPayload.get(key)` / `.set(key, value)` / `.delete(key)` / keys / reset,
`toDirective(format)`, `fromDirective`), `InvokePayload`
(`new(fnName)`, `.argValue(name, value)`, `.argInvocation(name, fnName, args)`,
`toDirective(format)` / `toFence(format)`, `fromDirective`, `fromCell(code)`,
`toInvokeSpec()`), `FnCell` (compose a whole cell: `invoke` / `ctx` /
`directive` / `toMarkdown()`), `typedDirectives(set)`.

#### example(s)

````ts
import { InvokePayload, CtxPayload, CtxOp, FnCell } from "@dyn-rt/fn-kernel";

const invoke = InvokePayload.new("add")
  .argValue("a", 2)
  .argInvocation("b", "double", { x: { type: "value", value: 21 } });
const fence = invoke.toFence("toml");
// ```toml dynrt://fn-kernel/invoke
// fn_name = "add"
// [arguments.a]
// type = "value"
// value = 2
// [arguments.b]
// type = "invocation"
// fn_name = "double"
// ...
// ```

const cell = FnCell.new().invoke(InvokePayload.new("add").argValue("a", 1).argValue("b", 2), "json").ctx(CtxOp.Set, CtxPayload.set("greeting", "hi"), "toml");
cell.toMarkdown(); // the whole code-cell markdown
const back = InvokePayload.fromCell(cell.toMarkdown()); // round-trips
````

## `src/adapters/kernel/default.ts` + `mod.ts`

### `DefaultFnKernel`

The default endpoint adapter: `DefaultFnKernel.new(registry?, ctx?)` (defaults:
fresh `DefaultFnRegistry` + `FnContext`), `registryHandle()`, `ctxHandle()`,
direct in-process `invoke(fnName, args)`, `executionCount()` / `interrupted()`
/ `shutdowns()` bookkeeping; `handle(request, ctx)` runs `executeCell`.

### `FnKernelProvisioner`, `registerOn`

`FnKernelProvisioner` serves the `fn` kernelspec (`FN_URI_PATTERN =
"dynrt://fn-kernel/**"`) launching `DefaultFnKernel` instances over a shared
registry+ctx; `registerOn(routerProvisioner, registry, ctx)` registers the spec
on any router provisioner (e.g. the md-uri-router-kernel's).

#### example(s)

```ts
import { DefaultFnKernel, DefaultFnRegistry, FnContext, FnKernelProvisioner, registerOn } from "@dyn-rt/fn-kernel";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";

const registry = DefaultFnRegistry.new();
// register fns...
const ctx = FnContext.new();
const provisioner = new FnKernelProvisioner(registry, ctx);
const server = DefaultJupyterServer.new(provisioner);
const kernel = server.startKernel("fn"); // a DefaultFnKernel over the shared registry+ctx
```

## `src/error.ts`

`FnKernelError` — closed vocabulary (class with `kind`), Display messages
verbatim from Rust (`unknown function: X`, `argument error: …`, `ctx error:
…`, …).

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
