// `are_equal`: recursive structural equality over reflected values (port of
// libs/rust/manipulation/src/application/are_equal.rs — go-json's
// `object.AreEqual`). Custom per-type checkers can be registered by
// constructor (the TS analogue of go's `AreEquals` map keyed by reflect.Type).

import { areEqual as reflectAreEqual, typeIdentityOf } from "@dyn-rt/reflect";

/** A custom equality checker for one concrete type (class), keyed by its constructor. */
export type CustomEqualFn = (left: unknown, right: unknown) => boolean;

/** Recursively checks whether `left` and `right` are structurally equal. */
export function areEqual(left: unknown, right: unknown): boolean {
  return areEqualWith(left, right, undefined);
}

/** areEqual with custom per-type equality checkers. */
export function areEqualWith(left: unknown, right: unknown, custom: Map<new (...args: never[]) => unknown, CustomEqualFn> | undefined): boolean {
  if (custom !== undefined) {
    const identity = typeIdentityOf(left);
    if (identity !== undefined) {
      const checker = custom.get(identity);
      if (checker !== undefined) return checker(left, right);
    }
  }
  return reflectAreEqual(left, right);
}
