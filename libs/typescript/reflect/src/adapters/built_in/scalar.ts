// Built-in adapter: scalars (primitives, null/undefined) — port of
// libs/rust/reflect/src/adapters/built_in/scalar/*.rs as plain functions.

import { kindOf, reflectRef } from "../../domain.js";

/** The value itself when it is a scalar, `undefined` on a kind mismatch. */
export function asScalar(value: unknown): unknown {
  return reflectRef(value) === "Scalar" ? value : undefined;
}

export function scalarNumber(value: unknown): number | undefined {
  return typeof value === "number" ? value : undefined;
}

export function scalarBigint(value: unknown): bigint | undefined {
  return typeof value === "bigint" ? value : undefined;
}

export function scalarBool(value: unknown): boolean | undefined {
  return typeof value === "boolean" ? value : undefined;
}

export function scalarString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

/** Scalars clone by identity. */
export function cloneScalar<T>(value: T): T {
  return value;
}

/** The zero value for a scalar's primitive kind (port of `reflect_zero`). */
export function zeroScalar(value: unknown): unknown {
  switch (kindOf(value)) {
    case "number":
      return 0;
    case "bigint":
      return 0n;
    case "boolean":
      return false;
    case "string":
      return "";
    case "undefined":
      return undefined;
    default:
      return null;
  }
}

/** Stable string: bools/numbers/bigints render via toString, strings as-is, null as "null". */
export function stableStringScalar(value: unknown): string {
  if (value === null) return "null";
  if (typeof value === "string") return value;
  if (typeof value === "boolean" || typeof value === "number" || typeof value === "bigint") {
    return String(value);
  }
  // symbol, undefined: no stable form, fall back to the kind name
  return kindOf(value);
}
