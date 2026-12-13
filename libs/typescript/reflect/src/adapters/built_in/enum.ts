// Built-in adapter: enums — port of
// libs/rust/reflect/src/adapters/built_in/enum/*.rs.
//
// TS has no runtime enum analogue: a TS `enum` compiles to a plain object
// (numeric enums are reverse-mapped), so `reflectRef` routes enums to `Map`,
// never to `Enum`. The `Enum` kind stays in the `ReflectKind` union for parity
// with the Rust enum. The helpers below detect TS enum objects when a caller
// needs to name the active variant.

/**
 * True when `value` looks like a compiled numeric TS enum object: it has at
 * least one numeric-string key mapping to a name that maps back to a number
 * (the reverse mapping `{ 0: "Red", Red: 0 }`). String enums (`{ Red: "RED" }`)
 * are indistinguishable from plain maps and return false.
 */
export function isTsEnumObject(value: unknown): boolean {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const proto: unknown = Object.getPrototypeOf(value);
  if (proto !== Object.prototype && proto !== null) return false;
  const map = value as Record<string, unknown>;
  for (const key of Object.keys(map)) {
    if (!/^\d+$/.test(key)) continue;
    const name = map[key];
    if (typeof name === "string" && typeof map[name] === "number") return true;
  }
  return false;
}
