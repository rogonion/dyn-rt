// dyn-rt-stack — the composition root of the dyn-rt runtime (ADR 0024). Port
// of libs/rust/runtime/stack.
//
// Every runtime piece (jupyter-server, jupyter-client, md-uri-router-kernel,
// fn-kernel, key-router-kernel, manipulation-kernel) is a single composite port
// or registry of fns with a `Default*` adapter, so a program that needs the
// whole runtime does not wire servers/clients/kernels by hand: it
// takes a `Stack` and overrides any piece at initialization.
//
// - `domain.ts` — `Stack`: the composed runtime: one `Server`, one `Client`,
//   plus handles to the router provisioner and the fn / key-router registries
//   (register functions and lookups through them).
// - `application.ts` — `StackBuilder` / `composeDefaultStack`: the default
//   wiring (in-process server; `dynrt` router with `fn` and
//   `key-router` registered; in-process client) and the override seams:
//   `withProvisioner` (take over the kernel set), `withServer`,
//   `withClient`, `withFnRegistry`, `withKeyRegistry`. The stack
//   implements no port itself, so this composition lives in `application.ts`,
//   not `adapters/` (ADR 0024).
//
// ```ts
// import { composeDefaultStack } from "@dyn-rt/stack";
//
// const stack = composeDefaultStack();
// const specs = stack.client().listKernelSpecs().map((s) => s.name);
// console.assert(specs.includes("dynrt"));
// console.assert(specs.includes("fn"));
// console.assert(specs.includes("key-router"));
// ```

export * from "./domain.ts";
export * from "./application.ts";
