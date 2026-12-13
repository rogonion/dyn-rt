// Built-in adapter: maps (plain objects, string keys) — port of
// libs/rust/reflect/src/adapters/built_in/map/*.rs.
//
// In TS a plain object IS the EntityMap (the Rust `EntityMap` adapter's
// role): string keys, insertion order preserved, values are already
// reflect-able references (no boxing needed).

import { isPlainObject } from "../../domain.js";
import { reflectClone, stableString } from "../../application.js";

export function asMap(value: unknown): Record<string, unknown> | undefined {
  return isPlainObject(value) ? value : undefined;
}

export function mapGet(map: Record<string, unknown>, key: string): unknown {
  return map[key];
}

export function mapSet(map: Record<string, unknown>, key: string, value: unknown): void {
  map[key] = value;
}

/** Returns false when the key was absent. */
export function mapDelete(map: Record<string, unknown>, key: string): boolean {
  if (!Object.prototype.hasOwnProperty.call(map, key)) {
    return false;
  }
  delete map[key];
  return true;
}

export function mapContainsKey(map: Record<string, unknown>, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(map, key);
}

export function mapKeys(map: Record<string, unknown>): string[] {
  return Object.keys(map);
}

export function mapLength(map: Record<string, unknown>): number {
  return Object.keys(map).length;
}

/** Deep clone of each value, key order preserved. */
export function cloneMap(map: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const key of Object.keys(map)) {
    out[key] = reflectClone(map[key]);
  }
  return out;
}

export function zeroMap(): Record<string, unknown> {
  return {};
}

/** `{k:v,k2:v2}` — entries in insertion order, keys/values rendered stably. */
export function stableStringMap(map: Record<string, unknown>): string {
  const parts = Object.keys(map).map((key) => `${key}:${stableString(map[key])}`);
  return `{${parts.join(",")}}`;
}
