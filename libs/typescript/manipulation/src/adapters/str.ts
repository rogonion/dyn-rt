// Adapters: string-path entry points (port of
// libs/rust/manipulation/src/adapters/mod.rs). Parsing uses jsonpath's regex
// tokenizer (the only place that adapter is driven from here), then delegates
// to the application use cases.

import { RegexPathTokenizer, parsePath } from "@dyn-rt/jsonpath";
import { deleteAt } from "../application/delete.ts";
import { forEach } from "../application/for_each.ts";
import { get } from "../application/get.ts";
import { set } from "../application/set.ts";

/** Parses `path` and gets the value(s) at it from `source`. */
export function getStr(source: unknown, path: string): unknown[] {
  return get(source, parsePath(new RegexPathTokenizer(), path));
}

/** Parses `path` and sets `value` at it in `source`. */
export function setStr(source: unknown, path: string, value: unknown): number {
  return set(source, parsePath(new RegexPathTokenizer(), path), value);
}

/** Parses `path` and deletes the value(s) at it from `source`. */
export function deleteStr(source: unknown, path: string): number {
  return deleteAt(source, parsePath(new RegexPathTokenizer(), path));
}

/** Parses `path` and calls `callback` for each value found at it in `source`. */
export function forEachStr(source: unknown, path: string, callback: (value: unknown) => boolean): void {
  forEach(source, parsePath(new RegexPathTokenizer(), path), callback);
}
