// Built-in adapter: structs (user class instances) — port of
// libs/rust/reflect/src/adapters/built_in/struct/*.rs.
//
// A class instance's fields are its own enumerable string keys; the
// prototype (the TS analogue of the struct type) is kept on clone.

import { className, reflectRef } from "../../domain.js";
import { reflectClone, reflectZero, stableString } from "../../application.js";

export function asClass(value: unknown): Record<string, unknown> | undefined {
  if (reflectRef(value) !== "Class") return undefined;
  return value as Record<string, unknown>;
}

export function classFieldNames(value: object): string[] {
  return Object.keys(value);
}

export function classGet(obj: object, name: string): unknown {
  return (obj as Record<string, unknown>)[name];
}

export function classSet(obj: object, name: string, value: unknown): void {
  (obj as Record<string, unknown>)[name] = value;
}

/** Prototype-preserving deep clone: same class, each field cloned. */
export function cloneClass(value: object): unknown {
  const clone: Record<string, unknown> = Object.create(Object.getPrototypeOf(value));
  for (const key of Object.keys(value)) {
    clone[key] = reflectClone((value as Record<string, unknown>)[key]);
  }
  return clone;
}

/** Same-prototype instance with every field zeroed. */
export function zeroClass(value: object): unknown {
  const zero: Record<string, unknown> = Object.create(Object.getPrototypeOf(value));
  for (const key of Object.keys(value)) {
    zero[key] = reflectZero((value as Record<string, unknown>)[key]);
  }
  return zero;
}

/** `Name#{field:value,...}` — class name plus fields in declaration (own-key) order. */
export function stableStringClass(value: object): string {
  const fields = Object.keys(value).map((key) => `${key}:${stableString((value as Record<string, unknown>)[key])}`);
  return `${className(value)}#{${fields.join(",")}}`;
}
