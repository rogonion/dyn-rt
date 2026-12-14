// Body (de)serialization (ADR 0002/0003), port of
// libs/rust/runtime/md-directive/src/adapters/directive_serde.rs: the ONLY
// place the toml/json/yaml format libraries are imported. Generic over the
// directive's target shape — each consumer defines its own (e.g. a kernel's
// request type); in TS that shape is simply the generic type parameter `T`.
//
// - `cast<T>(directive)` — body -> typed shape (the "cast"; `as` is a
//   keyword). Throws `NoBody` on pure-URI directives.
// - `directiveFromTyped(uri, format, instance)` — typed shape -> directive
//   with a body; `directivePure(uri, format)` — pure-URI directive.
// - `DirectiveCell` — compose directives into a whole code-cell markdown.
// - `fenceOf` / `fenceUrlOf` — single typed directive -> fence markdown.
//
// TS adaptation: serde's `Serialize`/`DeserializeOwned` bounds vanish (any `T`
// is serializable by the format libs); JSON is native `JSON.stringify` /
// `JSON.parse`, yaml/smol-toml provide `stringify`, and reflect's deser
// helpers (`fromStrByFormat`) provide yaml/toml parsing. Rust
// `Result<T, MdDirectiveError>` -> throw `MdDirectiveError`.

import type { Uri } from "@dyn-rt/uri";
import { uriToUriString } from "@dyn-rt/uri";
import { adapters as reflectAdapters } from "@dyn-rt/reflect";
import { stringify as stringifyToml } from "smol-toml";
import { stringify as stringifyYaml } from "yaml";
import type { Directives } from "../application.ts";
import { directive } from "../domain.ts";
import type { Directive } from "../domain.ts";
import { MdDirectiveError } from "../error.ts";

/** The payload formats the serde adapter knows. */
export type PayloadFormat = "toml" | "json" | "yaml";

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Deserializes the directive's body into `T` as the directive's format.
 * Throws `NoBody` when the directive is pure-URI.
 */
export function cast<T>(d: Directive): T {
  if (d.body === undefined) {
    throw MdDirectiveError.noBody(uriToUriString(d.uri));
  }
  return fromPayload<T>(d.format, d.body);
}

/** Serializes `instance` as `format` and wraps it in a directive with `uri` and a body. */
export function directiveFromTyped<T>(uri: Uri, format: string, instance: T): Directive {
  return directive(uri, format, toPayload(instance, format));
}

/** A pure-URI directive: no body. */
export function directivePure(uri: Uri, format: string): Directive {
  return directive(uri, format, undefined);
}

/**
 * First directive targeting `uri`, its body deserialized into `T`.
 * `undefined` when no directive targets `uri`.
 */
export function extractFirst<T>(set: Directives, uri: string): T | undefined {
  const d = set.get(uri);
  if (d === undefined) {
    return undefined;
  }
  return cast<T>(d);
}

/** Serializes `instance` as the declared `format` body text. */
export function toPayload(instance: unknown, format: string): string {
  switch (format) {
    case "json": {
      try {
        return JSON.stringify(instance, null, 2) ?? "null";
      } catch (err) {
        throw MdDirectiveError.payloadSerialize(format, errorMessage(err));
      }
    }
    case "yaml": {
      try {
        return stringifyYaml(instance);
      } catch (err) {
        throw MdDirectiveError.payloadSerialize(format, errorMessage(err));
      }
    }
    case "toml": {
      try {
        return tomlPayload(instance);
      } catch (err) {
        throw MdDirectiveError.payloadSerialize(format, errorMessage(err));
      }
    }
    default:
      throw MdDirectiveError.payloadSerialize(format, "unknown format (expected toml|json|yaml)");
  }
}

/** Parses raw body text as its declared `format` into the typed shape. */
export function fromPayload<T>(format: string, raw: string): T {
  if (format !== "json" && format !== "yaml" && format !== "toml") {
    throw MdDirectiveError.payloadParse(format, "unknown format (expected toml|json|yaml)");
  }
  try {
    if (format === "json") {
      return JSON.parse(raw) as T;
    }
    return reflectAdapters.extensions.fromStrByFormat(raw, format as "yaml" | "toml", false) as T;
  } catch (err) {
    throw MdDirectiveError.payloadParse(format, errorMessage(err));
  }
}

/** Renders a typed directive as a fenced block, spaced form. */
export function fenceOf<T>(uri: Uri, instance: T, format: string): string {
  return directiveFromTyped(uri, format, instance).toFence();
}

/** Renders a typed directive as a fenced block, url-like form. */
export function fenceUrlOf<T>(uri: Uri, instance: T, format: string): string {
  return directiveFromTyped(uri, format, instance).toFenceUrl();
}

/**
 * Composes directives into a whole code-cell markdown (the construction side;
 * `Directives.fromCode(cell.toMarkdown())` is the inverse).
 */
export class DirectiveCell {
  private directives: Directive[];

  private constructor() {
    this.directives = [];
  }

  static new(): DirectiveCell {
    return new DirectiveCell();
  }

  static fromDirectives(directives: Directive[]): DirectiveCell {
    const cell = new DirectiveCell();
    cell.directives = [...directives];
    return cell;
  }

  /** Serializes `instance` as `format` and appends the directive (with body). Chainable. */
  add<T>(uri: Uri, format: string, instance: T): this {
    this.directives.push(directiveFromTyped(uri, format, instance));
    return this;
  }

  /**
   * Appends a directive with a raw body text (no serde); an empty `body`
   * produces a pure-URI directive. Chainable.
   */
  addRaw(uri: Uri, format: string, body: string): this {
    const trimmed = body.trim();
    this.directives.push(directive(uri, format, trimmed === "" ? undefined : trimmed));
    return this;
  }

  /** Appends a pure-URI directive (no body). Chainable. */
  addPure(uri: Uri, format: string): this {
    this.directives.push(directivePure(uri, format));
    return this;
  }

  /** Renders the whole code-cell markdown (fences joined by blank lines). */
  toMarkdown(): string {
    return this.directives.map((d) => d.toFence()).join("\n");
  }

  len(): number {
    return this.directives.length;
  }

  isEmpty(): boolean {
    return this.directives.length === 0;
  }
}

// --- per-format helpers ------------------------------------------------------

/**
 * TOML serialization via smol-toml's `stringify`. smol-toml pads array
 * brackets (`[ "a", "b" ]`); the padding is collapsed outside string literals
 * so the output matches the toml-crate style (`["a", "b"]`) the shared test
 * tables pin.
 */
function tomlPayload(instance: unknown): string {
  const raw = stringifyToml(instance);
  let out = "";
  let inString = false;
  for (let i = 0; i < raw.length; i++) {
    const c = raw.charAt(i);
    if (inString) {
      out += c;
      if (c === "\\") {
        out += raw.charAt(i + 1);
        i += 1;
      } else if (c === '"') {
        inString = false;
      }
      continue;
    }
    if (c === '"') {
      inString = true;
      out += c;
      continue;
    }
    if (c === "[" && raw.charAt(i + 1) === " ") {
      out += "[";
      i += 1;
      continue;
    }
    if (c === "]" && out.endsWith(" ")) {
      out = `${out.slice(0, -1)}]`;
      continue;
    }
    out += c;
  }
  return out;
}
