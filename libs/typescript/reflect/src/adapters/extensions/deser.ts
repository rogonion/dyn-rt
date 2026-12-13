// Deserialization helpers (port of libs/rust/reflect/src/adapters/extensions/deser.rs,
// moved there from the old schema module): parse JSON / YAML / TOML text into
// a reflect-able value tree. Step 1 of 2-step deserialization (text ->
// general value tree; step 2 is interpretation by the consumer).
//
// YAML and TOML take a `native` flag: `native == false` normalizes the
// document into a JSON-shaped tree (Dates become ISO strings, bigints become
// numbers/strings) so all formats share one tree shape; `native == true`
// keeps the format's own values (a TOML datetime stays a real `Date`).
// JSON's native tree already is the JSON shape, so `fromJsonStr` takes no flag.

import { parse as parseYaml } from "yaml";
import { parse as parseToml } from "smol-toml";
import { ReflectError } from "../../error.js";

/** Normalize a parsed value into the JSON-shaped tree (drops undefined, Dates -> ISO strings). */
function toJsonTree(value: unknown): unknown {
  return JSON.parse(JSON.stringify(value)) as unknown;
}

/** Parses JSON text into a reflect-able value. */
export function fromJsonStr(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch (err) {
    throw ReflectError.deserializationFailed(`json: ${String(err)} in ${text}`);
  }
}

/**
 * Parses YAML text into a reflect-able value.
 * `native == false` parses into the JSON-shaped tree (core schema: timestamps
 * stay strings); `native == true` keeps YAML 1.1's own values (timestamps
 * become real `Date`s).
 */
export function fromYamlStr(text: string, native: boolean): unknown {
  try {
    const parsed: unknown = native ? parseYaml(text, { schema: "yaml-1.1" }) : parseYaml(text);
    return native ? parsed : toJsonTree(parsed);
  } catch (err) {
    throw ReflectError.deserializationFailed(`yaml${native ? " (native)" : ""}: ${String(err)} in ${text}`);
  }
}

/**
 * Parses TOML text into a reflect-able value.
 * `native == false` parses into the JSON-shaped tree; `native == true` keeps TOML's own values (datetimes stay `Date`s).
 */
export function fromTomlStr(text: string, native: boolean): unknown {
  try {
    const parsed: unknown = parseToml(text);
    return native ? parsed : toJsonTree(parsed);
  } catch (err) {
    throw ReflectError.deserializationFailed(`toml${native ? " (native)" : ""}: ${String(err)} in ${text}`);
  }
}

/** Parses `text` in the given `format` ("json" | "yaml" | "toml"); JSON ignores `native`. */
export function fromStrByFormat(text: string, format: "json" | "yaml" | "toml", native = false): unknown {
  switch (format) {
    case "json":
      return fromJsonStr(text);
    case "yaml":
      return fromYamlStr(text, native);
    case "toml":
      return fromTomlStr(text, native);
  }
}
