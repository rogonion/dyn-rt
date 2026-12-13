// Built-in adapter: sequences (arrays) — port of
// libs/rust/reflect/src/adapters/built_in/sequence/*.rs.
//
// Clone is ELEMENT-WISE through each element's own clone (the Rust `JsonSeq`
// semantics): a `Vec<Box<dyn Reflect>>` clones each element's concrete type,
// it does not re-box the trait object.

import { reflectClone } from "../../application.ts";
import { stableString } from "../../application.ts";

export function asSequence(value: unknown): unknown[] | undefined {
  return Array.isArray(value) ? value : undefined;
}

export function seqLength(seq: unknown[]): number {
  return seq.length;
}

/** `undefined` when out of range. */
export function seqGet(seq: unknown[], index: number): unknown {
  return seq[index];
}

/** Sets index, growing the array with `undefined` when needed. */
export function seqSet(seq: unknown[], index: number, value: unknown): void {
  while (seq.length <= index) {
    seq.push(undefined);
  }
  seq[index] = value;
}

export function seqPush(seq: unknown[], value: unknown): void {
  seq.push(value);
}

export function seqDeleteIndex(seq: unknown[], index: number): void {
  if (index < seq.length) {
    seq.splice(index, 1);
  }
}

/** Element-wise deep clone (each element cloned through its own kind). */
export function cloneSequence(seq: unknown[]): unknown[] {
  return seq.map((item) => reflectClone(item));
}

export function zeroSequence(): unknown[] {
  return [];
}

/** `[a|b|c]` — elements joined with `|`. */
export function stableStringSequence(seq: unknown[]): string {
  return `[${seq.map((item) => stableString(item)).join("|")}]`;
}
