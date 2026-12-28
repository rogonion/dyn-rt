// The default `UriKernelRegistry` implementation (ADR 0018), port of
// libs/rust/runtime/md-uri-router-kernel/src/adapters/kernel/pattern_registry.rs:
// a registration-ordered list of entries, each with parsed uri patterns (via
// @dyn-rt/uri-matcher) and/or format tokens, mapped to a kernel spec name.
// Matching: within a dimension XOR (any pattern matches / format membership),
// across dimensions AND (when both declared, both must match the same
// directive); first matching entry wins. Single-threaded in-process, so the
// Rust `Mutex<Vec<Entry>>` collapses to a plain array.

import type { Uri } from "@dyn-rt/uri";
import { debugStr } from "@dyn-rt/uri";
import type { UriPattern } from "@dyn-rt/uri-matcher";
import { matches, parsePattern } from "@dyn-rt/uri-matcher";

import type { UriKernelRegistry } from "../../domain/kernel.ts";
import { MdUriRouterKernelError } from "../../error.ts";

/** One registry entry. */
interface Entry {
  patterns: UriPattern[];
  formats: string[];
  kernel: string;
}

/**
 * Whether this entry matches the directive (`uri`, `format`): every declared
 * dimension must match — XOR within, AND across.
 */
function entryMatches(entry: Entry, uri: Uri, format: string): boolean {
  const uriHit = entry.patterns.length === 0 || entry.patterns.some((p) => matches(p, uri));
  const formatHit = entry.formats.length === 0 || entry.formats.includes(format);
  return uriHit && formatHit;
}

/** The default `UriKernelRegistry`: uri-matcher patterns + format tokens. */
export class PatternUriKernelRegistry implements UriKernelRegistry {
  private readonly entries: Entry[] = [];

  /** Creates an empty registry. */
  static new(): PatternUriKernelRegistry {
    return new PatternUriKernelRegistry();
  }

  register(uriPatterns: string[], formats: string[], kernel: string): void {
    if (uriPatterns.length === 0 && formats.length === 0) {
      throw MdUriRouterKernelError.invalidRegistration(`registering kernel ${debugStr(kernel)} needs at least one uri pattern or format`);
    }
    const patterns: UriPattern[] = uriPatterns.map((raw) => {
      try {
        return parsePattern(raw);
      } catch (err) {
        throw MdUriRouterKernelError.invalidPattern(raw, err instanceof Error ? err.message : String(err));
      }
    });
    this.entries.push({ patterns, formats: [...formats], kernel });
  }

  registerUri(pattern: string, kernel: string): void {
    this.register([pattern], [], kernel);
  }

  registerFormat(format: string, kernel: string): void {
    this.register([], [format], kernel);
  }

  find(uri: Uri, format: string): string | undefined {
    return this.entries.find((entry) => entryMatches(entry, uri, format))?.kernel;
  }

  len(): number {
    return this.entries.length;
  }

  isEmpty(): boolean {
    return this.len() === 0;
  }
}
