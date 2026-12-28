// dyn-rt manipulation-kernel domain (port of
// libs/rust/runtime/manipulation-kernel/src/domain.rs): the fn names and the
// ctx key that make up the "manipulation kernel" — the current document lives
// in the fn-kernel's session FnContext under DOC_CTX_KEY, defaulting to an
// empty object.
//
// TS adaptation: `Box<dyn Reflect>` collapses to `unknown` (native JS values
// ARE the reflect values).

import type { FnContext } from "@dyn-rt/fn-kernel";

/** `manipulation.get { path }` — all matches at `path` in the current document, returned as an array (empty = no match). */
export const FN_GET = "manipulation.get";
/** `manipulation.set { path, value }` — set `value` at `path` (applied as-is, no conversion); returns the number of values set. */
export const FN_SET = "manipulation.set";
/** `manipulation.delete { path }` — delete all matches at `path`; returns the number deleted. */
export const FN_DELETE = "manipulation.delete";
/** `manipulation.doc.get` — the whole current document. */
export const FN_DOC_GET = "manipulation.doc.get";
/** `manipulation.doc.set { value }` — replace the current document. */
export const FN_DOC_SET = "manipulation.doc.set";
/** `manipulation.doc.reset` — clear the current document back to an empty object. */
export const FN_DOC_RESET = "manipulation.doc.reset";

/** Every fn `registerManipulation` registers. */
export const ALL_MANIPULATION_FNS: readonly string[] = [FN_GET, FN_SET, FN_DELETE, FN_DOC_GET, FN_DOC_SET, FN_DOC_RESET];

/** The FnContext key holding the current document. */
export const DOC_CTX_KEY = "manipulation.doc";

/** The current document: the ctx value under DOC_CTX_KEY, or an empty object when unset. */
export function currentDoc(ctx: FnContext): unknown {
  return ctx.get(DOC_CTX_KEY) ?? {};
}
