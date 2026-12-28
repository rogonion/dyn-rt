// Envelope-metadata cache of a cell's parsed directives (the only place JSON
// serialization of the cache happens — ADR 0002/0003; in TS JSON is native).
// The router writes the cache under `DIRECTIVES_CACHE_KEY` when forwarding;
// downstream kernels read it with `cachedDirectives` and skip re-parsing the
// markdown. The value is a JSON string, so it is uniform across in-process
// (EntityMap) and wire (JSON envelope metadata) transports. Port of
// libs/rust/runtime/md-uri-router-kernel/src/adapters/envelope_cache.rs.

import type { Directive } from "@dyn-rt/md-directive";
import { Directives, directive } from "@dyn-rt/md-directive";
import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import { scalarString } from "@dyn-rt/reflect";
import type { Uri } from "@dyn-rt/uri";
import { parse, uriToUriString } from "@dyn-rt/uri";

import { DIRECTIVES_CACHE_KEY } from "../domain/kernel.ts";
import { MdUriRouterKernelError } from "../error.ts";

/** The JSON wire shape of one cached directive. */
interface CachedDirective {
  uri: string;
  format: string;
  body: string | null;
}

/**
 * Serializes `set` as JSON and stores it under [`DIRECTIVES_CACHE_KEY`].
 * Throws `MdUriRouterKernelError` (Adapter) when serialization fails.
 */
export function cacheDirectives(metadata: EntityMap, set: Directives): void {
  const cached: CachedDirective[] = set.asSlice().map((d) => ({
    uri: uriToUriString(d.uri),
    format: d.format,
    body: d.body ?? null,
  }));
  let json: string;
  try {
    json = JSON.stringify(cached);
  } catch (err) {
    throw MdUriRouterKernelError.adapter(err);
  }
  metadata[DIRECTIVES_CACHE_KEY] = json;
}

/**
 * Reads the cached directives from envelope metadata, if present and valid.
 * `undefined` when absent/malformed — callers then parse the code themselves.
 */
export function cachedDirectives(metadata: EntityMap): Directives | undefined {
  const raw = scalarString(metadata[DIRECTIVES_CACHE_KEY]);
  if (raw === undefined) {
    return undefined;
  }
  let cached: unknown;
  try {
    cached = JSON.parse(raw);
  } catch {
    return undefined; // malformed JSON
  }
  if (!Array.isArray(cached)) {
    return undefined;
  }
  const directives: Directive[] = [];
  for (const entry of cached) {
    // the Rust `CachedDirective` deserialization: uri/format are required
    // strings, body is a required Option<String> (null or string)
    if (typeof entry !== "object" || entry === null) {
      return undefined;
    }
    const record = entry as Record<string, unknown>;
    if (typeof record.uri !== "string" || typeof record.format !== "string") {
      return undefined;
    }
    if (!("body" in record) || (record.body !== null && typeof record.body !== "string")) {
      return undefined;
    }
    let uri: Uri | undefined;
    try {
      const reference = parse(record.uri);
      if ("Absolute" in reference) {
        uri = reference.Absolute;
      }
    } catch {
      // not a valid URI reference — the entry is skipped (Rust `if let Ok(Absolute)`)
    }
    if (uri === undefined) {
      continue;
    }
    directives.push(directive(uri, record.format, record.body === null ? undefined : (record.body as string)));
  }
  return Directives.fromDirectives(directives);
}
