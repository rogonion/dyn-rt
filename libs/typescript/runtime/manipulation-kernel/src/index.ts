// dyn-rt manipulation-kernel module (port of
// libs/rust/runtime/manipulation-kernel): manipulation actions **on top of
// the fn-kernel**, not a kernel backend of their own.
//
// This module registers the `manipulation.*` functions into a shared
// fn-kernel `FnRegistry`: get / set / delete at a JSONPath over a **current
// document** held in the fn-kernel's session `FnContext` under `DOC_CTX_KEY`,
// plus `doc.get` / `doc.set` / `doc.reset` for the document itself. A notebook
// cell is an ordinary `dynrt://fn-kernel/invoke` directive with
// `fn_name = "manipulation.set"` etc. — routed to the fn-kernel like any other
// fn.
//
// - `domain.ts` — the fn names, the ctx doc key, and the current-doc helper.
// - `application.ts` — `registerManipulation`, which registers all
//   `manipulation.*` fns on any registry.
// - `adapters/directives.ts` — typed cell builders (`ManipCell`) that
//   construct/deconstruct these invoke cells without string concatenation.
//
// ```ts
// import { DefaultFnRegistry } from "@dyn-rt/fn-kernel";
// import { registerManipulation } from "@dyn-rt/manipulation-kernel";
//
// const registry = DefaultFnRegistry.new();
// registerManipulation(registry);
// const names = registry.names();
// console.assert(names.includes("manipulation.get"));
// console.assert(names.includes("manipulation.doc.set"));
// ```

export * from "./domain.ts";
export * from "./application.ts";
export * from "./adapters/directives.ts";
