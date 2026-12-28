# @dyn-rt/stack

The **composed dyn-rt runtime** (ADR 0024): a `Stack` holding one jupyter
`Server` + one jupyter `Client` + the router provisioner + fn registry + fn
context + key registry — every piece a handle you can swap at initialization.
`composeDefaultStack()` builds the full default wiring; `StackBuilder` exposes
each piece as an override seam. Port of `libs/rust/runtime/stack`.

Features:

- `Stack` — getters `server()`, `client()`, `routerProvisioner()`,
  `fnRegistry()`, `fnContext()`, `keyRegistry()`; the parts are the port
  interfaces themselves (TS references replace the Rust `Arc<dyn Port>`)
- `composeDefaultStack()` — in-process `DefaultJupyterServer` with the `dynrt`
  md-uri-router-kernel plus the `fn` and `key-router` specs registered on its
  provisioner, `registerManipulation` on the shared fn registry,
  `wireRouter` for the key-router's back-channel, and a `DefaultJupyterClient`
  over `LocalTransport` with session `dyn-rt-stack` / username `dyn-rt`
- `StackBuilder` — `withProvisioner` / `withFnRegistry` / `withKeyRegistry` /
  `withServer` / `withClient` / `withIdentity`, then `build()`; a custom
  provisioner is served exactly as configured (default fn/key-router
  registration is skipped)

Use cases:

- drive the whole runtime from a program: `stack.client()` to open sessions and
  execute cells, `stack.fnRegistry()` to register functions, `stack.fnContext()`
  to set ctx values in-program, `stack.keyRegistry()` to register lookups
- override any single piece (e.g. a disk-backed contents service via
  `withServer(DefaultJupyterServer.withParts(...))`) without rebuilding the rest

## Contents

- [@dyn-rt/stack](#dyn-rt-stack)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/application.ts`](#srcapplicationts)

## `src/domain.ts`

### `Stack`

The composed runtime: `server()`, `client()`, `routerProvisioner()`,
`fnRegistry()`, `fnContext()`, `keyRegistry()` — all port handles, held by
reference.

## `src/application.ts`

### `composeDefaultStack()` / `StackBuilder`

`composeDefaultStack()` = `StackBuilder.new().build()`. The builder's
`withX(...)` methods each override one piece; `build()` wires the defaults and
returns the `Stack`.

#### example(s)

````ts
import { composeDefaultStack } from "@dyn-rt/stack";
import { registerFn } from "@dyn-rt/fn-kernel";
import { clientOpenSession, clientExecute } from "@dyn-rt/jupyter-client";

const stack = composeDefaultStack();
stack.client().session(); // "dyn-rt-stack"
stack
  .server()
  .listSpecs()
  .map((s) => s.name); // ["dynrt", "fn", "key-router"]

// register a function on the shared registry, then run a cell that calls it
registerFn(stack.fnRegistry()!, "add", (args) => (args.a as number) + (args.b as number));

const session = await clientOpenSession(stack.client(), "demo.ipynb");
const kernel = await stack.client().startKernel(session.kernel.name); // "dynrt" router
const cell = '```toml dynrt://fn-kernel/invoke\nfn_name = "add"\n[arguments.a]\ntype = "value"\nvalue = 2\n[arguments.b]\ntype = "value"\nvalue = 40\n```\n';
const outcome = await clientExecute(stack.client(), kernel.id, cell, "cell-1", session.id);
outcome.reply.envelope.header.msgType; // "execute_reply" — routed dynrt -> fn-kernel -> add

// in-program ctx values are visible to kernels:
stack.fnContext()!.set("greeting", "hi");
````

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
