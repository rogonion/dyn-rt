// Built-in adapter: unknowns (opaque leaves: Date, Map, Set, RegExp,
// functions, ...) — port of libs/rust/reflect/src/adapters/built_in/unknown/*.rs.

import { reflectTypeName } from "../../domain.js";

/** Deep clone where the leaf knows how: Date/Map/Set/RegExp clone, the rest are returned as-is. */
export function cloneUnknown(value: unknown): unknown {
  if (value instanceof Date) return new Date(value.getTime());
  if (value instanceof Map) return new Map(value);
  if (value instanceof Set) return new Set(value);
  if (value instanceof RegExp) return new RegExp(value.source, value.flags);
  return value;
}

/** Opaque leaves have no zero. */
export function zeroUnknown(): undefined {
  return undefined;
}

/** Stable string for opaque leaves: Date renders ISO, the rest render their type name. */
export function stableStringUnknown(value: unknown): string {
  if (value instanceof Date) return value.toISOString();
  return reflectTypeName(value);
}
