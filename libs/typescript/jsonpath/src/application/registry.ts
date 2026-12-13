// The registry registration use case (port of
// libs/rust/jsonpath/src/application/registry.rs): parse + canonicalize + set
// into any PathRegistry port implementation.

import { parsePath } from "./parse.ts";
import type { PathTokenizer } from "../domain/parse.ts";
import { PathPattern, SetMode, type PathRegistry } from "../domain/registry.ts";

/**
 * Parse `path` with `tokenizer` and register the canonical pattern under
 * `name` in `registry` (see PathRegistry.set for the mode semantics).
 * Parse/validity errors surface here, at registration time (thrown as
 * PathRegistryError).
 */
export function registerPath<V>(tokenizer: PathTokenizer, registry: PathRegistry<V>, name: string, path: string, value: V, mode: SetMode): void {
  const pattern = PathPattern.new(parsePath(tokenizer, path));
  registry.set(name, pattern, value, mode);
}
