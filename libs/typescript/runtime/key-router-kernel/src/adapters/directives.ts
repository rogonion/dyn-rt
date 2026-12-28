// Typed construction + deconstruction of key-router-kernel directives
// (ADR 0002/0003), port of
// libs/rust/runtime/key-router-kernel/src/adapters/directives.rs: build
// lookup cells from a typed struct — no string concatenation — and read them
// back typed, on top of @dyn-rt/md-directive's serde adapter
// (`adapters.cast` / `directiveFromTyped` / `fenceOf`):
//
// ```toml
// type = "jsonpath"     # optional; default "hashmap"
// key = "$.refs.add"    # any JSON-shaped scalar key
// ```
//
// is `LookupPayload.jsonpath("$.refs.add")`. The inject side is typed too:
// `ResolvedDirective.toDirective` / `toFence` build the fence a registry
// entry injects into the cell.
//
// TS adaptation: serde's `Serialize`/`DeserializeOwned` bounds vanish (the
// format libs in md-directive's serde adapter handle any JSON-shaped value);
// the wire field names keep the Rust serde names (`type`, `key`) so the
// shared `.ipynb` fixtures and the toml/json/yaml wire shapes match exactly.
// Rust `Result<T, KeyRouterError>` -> throw `KeyRouterError`.

import { adapters, extract } from "@dyn-rt/md-directive";
import type { Directive, Directives } from "@dyn-rt/md-directive";
import { areEqual } from "@dyn-rt/reflect";
import type { Uri } from "@dyn-rt/uri";
import { hostToUriString, parse, uriToUriString } from "@dyn-rt/uri";

import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, KERNEL_AUTHORITY, LOOKUP_URI } from "../domain/kernel.ts";
import { LookupKey } from "../domain/kernel.ts";
import { isLookup } from "../domain/lookup.ts";
import type { LookupRequest } from "../domain/lookup.ts";
import { errorMessage, KeyRouterError } from "../error.ts";

/** An arbitrary payload value — the JSON shape, uniform across the toml/json/yaml body formats. */
export type PayloadValue = unknown;

/** The wire shape of the lookup payload (serde field names: `type` + `key`). */
interface LookupWire {
  type?: string;
  key: PayloadValue;
}

/** Parses an absolute-URI constant (Rust `lookup_uri`'s expect). */
function absUri(text: string): Uri {
  const reference = parse(text);
  if ("Absolute" in reference) {
    return reference.Absolute;
  }
  throw new Error(`${text} must be an absolute URI`);
}

/** The lookup op's parsed URI (`dynrt://key-router-kernel/lookup`). */
export function lookupUri(): Uri {
  return absUri(LOOKUP_URI);
}

/**
 * The typed body of a `dynrt://key-router-kernel/lookup` directive.
 */
export class LookupPayload {
  /** The lookup processor `type` (wire field name `type`; `undefined` = default `"hashmap"`, not serialized). */
  readonly processorType: string | undefined;
  /** The lookup `key` — any JSON-shaped scalar (string / number / bool). */
  readonly key: PayloadValue;

  private constructor(processorType: string | undefined, key: PayloadValue) {
    this.processorType = processorType;
    this.key = key;
  }

  /** A lookup with the default (`hashmap`) processor and the given key. */
  static hashmap(key: PayloadValue): LookupPayload {
    return LookupPayload.new(undefined, key);
  }

  /** A lookup under the `jsonpath` processor with a JSONPath string key. */
  static jsonpath(path: string): LookupPayload {
    return new LookupPayload(JSONPATH_PROCESSOR, path);
  }

  /** A lookup under an explicit processor `type` (or the default) with a key. */
  static new(processorType: string | undefined, key: PayloadValue): LookupPayload {
    return new LookupPayload(processorType, key);
  }

  /** The processor `type` this payload selects (default `"hashmap"`). */
  processor(): string {
    return this.processorType ?? HASHMAP_PROCESSOR;
  }

  /** The wire shape (serde field order: `type` first, then `key`; `type` omitted when default). */
  toWire(): LookupWire {
    if (this.processorType !== undefined) {
      return { type: this.processorType, key: this.key };
    }
    return { key: this.key };
  }

  /** Structural equality with another payload (Rust `PartialEq`). */
  equals(other: LookupPayload): boolean {
    return this.processorType === other.processorType && areEqual(this.key, other.key);
  }

  /** Builds the lookup directive (body serialized as `format`). */
  toDirective(format: string): Directive {
    try {
      return adapters.directiveFromTyped(lookupUri(), format, this.toWire());
    } catch (err) {
      throw KeyRouterError.payload(errorMessage(err));
    }
  }

  /** Renders just the lookup fence (spaced form) as `format`. */
  toFence(format: string): string {
    try {
      return adapters.fenceOf(lookupUri(), this.toWire(), format);
    } catch (err) {
      throw KeyRouterError.payload(errorMessage(err));
    }
  }

  /**
   * Deconstructs a lookup directive back into the typed payload. Throws
   * `Payload` when the directive is not `dynrt://key-router-kernel/lookup`.
   */
  static fromDirective(directive: Directive): LookupPayload {
    if (!isLookup(directive)) {
      throw KeyRouterError.payload(`not a lookup directive: ${uriToUriString(directive.uri)} (authority ${KERNEL_AUTHORITY})`);
    }
    let wire: LookupWire;
    try {
      wire = adapters.cast<LookupWire>(directive);
    } catch (err) {
      throw KeyRouterError.payload(errorMessage(err));
    }
    return new LookupPayload(wire.type, wire.key);
  }

  /**
   * Reads the first lookup directive out of a code cell's markdown.
   * `undefined` when the cell has no lookup directive.
   */
  static fromCell(code: string): LookupPayload | undefined {
    let set: Directives;
    try {
      set = extract(code);
    } catch (err) {
      throw KeyRouterError.payload(errorMessage(err));
    }
    const directive = set.get(LOOKUP_URI);
    return directive !== undefined ? LookupPayload.fromDirective(directive) : undefined;
  }

  /**
   * Bridges the typed payload to the domain execution input: the key as a
   * [`LookupKey`] (already a JSON value — just `LookupKey.fromReflect`
   * normalization) + the processor type.
   */
  toLookupRequest(): LookupRequest {
    return { processorType: this.processor(), key: LookupKey.fromReflect(this.key) };
  }
}

/**
 * Extracts the lookup directive of a parsed cell as a typed payload, if any.
 */
export function lookupOf(set: Directives): LookupPayload | undefined {
  for (const directive of set.asSlice()) {
    if (directive.uri.authority !== null && hostToUriString(directive.uri.authority.host) === KERNEL_AUTHORITY) {
      return LookupPayload.fromDirective(directive);
    }
  }
  return undefined;
}
