// dyn-rt manipulation-kernel application (port of
// libs/rust/runtime/manipulation-kernel/src/application.rs):
// `registerManipulation` — the `manipulation.*` fns registered into a shared
// fn-kernel FnRegistry. Each fn is an ordinary registered fn
// `(args: EntityMap, ctx: FnContext) => unknown` implemented over
// @dyn-rt/manipulation (get/set/delete at a JSONPath).
//
// Arguments arrive already resolved by the fn-kernel: a `type = "value"`
// literal is normalized to a native value, a `type = "invocation"` argument is
// the native value produced by calling another registered fn — so
// `manipulation.set`'s `value` may be either, and native values reach the
// document through invocations (e.g. a ctx reader fn).
//
// TS adaptation: Rust `Result<T, FnKernelError>` -> throw `FnKernelError`;
// `Box<dyn Reflect>` -> `unknown`.

import type { FnContext, FnRegistry } from "@dyn-rt/fn-kernel";
import { FnKernelError, registerFn } from "@dyn-rt/fn-kernel";
import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import { deleteStr, getStr, setStr } from "@dyn-rt/manipulation";
import type { ManipulationError } from "@dyn-rt/manipulation";
import { reflectClone, scalarString } from "@dyn-rt/reflect";

import { DOC_CTX_KEY, FN_DELETE, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET, FN_SET, currentDoc } from "./domain.ts";

/**
 * Registers every `manipulation.*` fn on `registry` (replacing same-named
 * entries). Call once per shared registry — e.g. the dyn-rt-stack does this
 * on its default fn registry, so every launched fn-kernel can run them.
 */
export function registerManipulation(registry: FnRegistry): void {
  registerFn(registry, FN_GET, manipGet);
  registerFn(registry, FN_SET, manipSet);
  registerFn(registry, FN_DELETE, manipDelete);
  registerFn(registry, FN_DOC_GET, manipDocGet);
  registerFn(registry, FN_DOC_SET, manipDocSet);
  registerFn(registry, FN_DOC_RESET, manipDocReset);
}

/** Reads a required string argument. */
function argStr(args: EntityMap, name: string): string {
  const value = scalarString(args[name]);
  if (value === undefined) {
    throw FnKernelError.argError(`argument '${name}' is required and must be a string`);
  }
  return value;
}

/** Reads a required value argument (already resolved to a native value by the fn-kernel). */
function argValue(args: EntityMap, name: string): unknown {
  const value = args[name];
  if (value === undefined) {
    throw FnKernelError.argError(`argument '${name}' is required`);
  }
  return reflectClone(value);
}

/** Maps a manipulation failure to the fn-kernel's `FnFailed`. */
function fnFailed(name: string, err: ManipulationError): FnKernelError {
  return FnKernelError.fnFailed(name, err.message);
}

/** `manipulation.get { path }` → array of all matches (empty array = no match). */
function manipGet(args: EntityMap, ctx: FnContext): unknown {
  const path = argStr(args, "path");
  const doc = currentDoc(ctx);
  let matches: unknown[];
  try {
    matches = getStr(doc, path);
  } catch (err) {
    throw fnFailed(FN_GET, err as ManipulationError);
  }
  return matches.map((m) => reflectClone(m));
}

/** `manipulation.set { path, value }` → number of values set. `value` is applied as-is (no conversion) — a structural mismatch fails with the reflect error. */
function manipSet(args: EntityMap, ctx: FnContext): unknown {
  const path = argStr(args, "path");
  const value = argValue(args, "value");
  const doc = currentDoc(ctx);
  let count: number;
  try {
    count = setStr(doc, path, value);
  } catch (err) {
    throw fnFailed(FN_SET, err as ManipulationError);
  }
  ctx.set(DOC_CTX_KEY, doc);
  return count;
}

/** `manipulation.delete { path }` → number of values deleted. */
function manipDelete(args: EntityMap, ctx: FnContext): unknown {
  const path = argStr(args, "path");
  const doc = currentDoc(ctx);
  let count: number;
  try {
    count = deleteStr(doc, path);
  } catch (err) {
    throw fnFailed(FN_DELETE, err as ManipulationError);
  }
  ctx.set(DOC_CTX_KEY, doc);
  return count;
}

/** `manipulation.doc.get` → the whole current document. */
function manipDocGet(_args: EntityMap, ctx: FnContext): unknown {
  return currentDoc(ctx);
}

/** `manipulation.doc.set { value }` → replace the current document (returns 1). */
function manipDocSet(args: EntityMap, ctx: FnContext): unknown {
  const value = argValue(args, "value");
  ctx.set(DOC_CTX_KEY, value);
  return 1;
}

/** `manipulation.doc.reset` → clear the current document (returns true when a document was present). */
function manipDocReset(_args: EntityMap, ctx: FnContext): unknown {
  return ctx.delete(DOC_CTX_KEY);
}
