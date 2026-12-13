// Reflect domain (port of libs/rust/reflect/src/domain.rs, adapted to TS):
// TypeScript has runtime introspection, so the Rust trait system collapses
// into a kind-routing function over native values. This module absorbs what
// used to be @dyn-rt/shared's kind.ts/value.ts (ADR 0016: no separate shared
// module — kind discrimination and the JSON value model live here).

// ---------------------------------------------------------------------------
// runtime value kinds (port of shared's kind.ts)
// ---------------------------------------------------------------------------

/**
 * The runtime kind of a value:
 * - `null` / `undefined` — the two "nothing" values (only `null` is JSON)
 * - `boolean` / `number` / `bigint` / `string` / `symbol` — primitives
 * - `function` — callable
 * - `array` — `Array.isArray`
 * - `date` — `instanceof Date`
 * - `plain-object` — prototype is `Object.prototype` or null (JSON object shape)
 * - `class-instance` — any other object: user class instances, boxed
 *   primitives (`new Number(5)` → class-instance with className "Number"),
 *   Map, Set, RegExp, etc.
 */
export type ValueKind = "null" | "undefined" | "boolean" | "number" | "bigint" | "string" | "symbol" | "function" | "array" | "date" | "plain-object" | "class-instance";

/** Discriminate the runtime kind of any value. */
export function kindOf(value: unknown): ValueKind {
  if (value === null) return "null";
  if (value === undefined) return "undefined";

  const primitiveKind = typeof value;
  if (primitiveKind === "boolean") return "boolean";
  if (primitiveKind === "number") return "number";
  if (primitiveKind === "bigint") return "bigint";
  if (primitiveKind === "string") return "string";
  if (primitiveKind === "symbol") return "symbol";
  if (primitiveKind === "function") return "function";

  // typeof === "object" from here on
  if (Array.isArray(value)) return "array";
  if (value instanceof Date) return "date";
  if (isPlainObject(value)) return "plain-object";
  return "class-instance";
}

/** True for objects whose prototype is `Object.prototype` or null (the JSON object shape). */
export function isPlainObject(value: unknown): value is JsonObject {
  if (typeof value !== "object" || value === null) return false;
  const proto: unknown = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

/** True for non-plain objects: class instances, boxed primitives, Map/Set/RegExp, ... */
export function isClassInstance(value: unknown): boolean {
  return kindOf(value) === "class-instance";
}

/** The constructor name of a class-instance (e.g. "User", "Number"), for error messages. */
export function className(value: object): string {
  const ctor = (value as { constructor?: { name?: string } }).constructor;
  return ctor?.name ?? "Object";
}

// ---------------------------------------------------------------------------
// the JSON value model (port of shared's value.ts; ADR 0010)
// ---------------------------------------------------------------------------

/** A JSON object: string keys to JSON values, insertion-ordered. */
export type JsonObject = { [key: string]: JsonValue };

/**
 * A JSON value: native JS JSON shapes. Numbers are IEEE-754 doubles — big
 * integers beyond 2^53 go through `bigint`, which is NOT a JsonValue (see
 * `kindOf` for distinguishing them at runtime).
 */
export type JsonValue = null | boolean | number | string | JsonValue[] | JsonObject;

/** Human-readable JSON type name ("null" | "boolean" | "number" | "string" | "array" | "object"). */
export function jsonTypeName(value: JsonValue): string {
  if (value === null) return "null";
  if (typeof value === "boolean") return "boolean";
  if (typeof value === "number") return "number";
  if (typeof value === "string") return "string";
  if (Array.isArray(value)) return "array";
  return "object";
}

// ---------------------------------------------------------------------------
// reflect routing (port of Rust's ReflectRef / ReflectKind)
// ---------------------------------------------------------------------------

/**
 * The structural category of a value, mirroring Rust's `ReflectKind`:
 * - `Scalar` — primitives and null/undefined (leaves)
 * - `Sequence` — arrays
 * - `Map` — plain objects (string keys); a plain object IS the TS EntityMap
 * - `Class` — user class instances (field set = own enumerable keys, prototype kept)
 * - `Unknown` — opaque leaves we do not traverse into (Date, Map, Set, RegExp, functions)
 * - `Enum` / `Indirection` — kept for parity with the Rust enum; TS has no
 *   runtime analogue (TS enums compile to plain objects, there are no pointer
 *   wrappers), so `reflectRef` never returns them: enums route to `Map`,
 *   wrappers to `Class`/`Unknown`.
 */
export type ReflectKind = "Scalar" | "Sequence" | "Map" | "Class" | "Enum" | "Indirection" | "Unknown";

/** Route a value to its structural category. Kind and access cannot disagree. */
export function reflectRef(value: unknown): ReflectKind {
  switch (kindOf(value)) {
    case "array":
      return "Sequence";
    case "plain-object":
      return "Map";
    case "class-instance": {
      // boxed primitives (new Number/String/Boolean) are scalar leaves
      if (value instanceof Number || value instanceof String || value instanceof Boolean) {
        return "Scalar";
      }
      // built-in JS objects with native constructors (Map, Set, RegExp, Promise, ...)
      // are opaque leaves; only user classes route to Class
      const ctor = (value as object).constructor as { toString(): string } | undefined;
      if (ctor !== undefined && ctor.toString().includes("[native code]")) {
        return "Unknown";
      }
      return "Class";
    }
    case "null":
    case "undefined":
    case "boolean":
    case "number":
    case "bigint":
    case "string":
    case "symbol":
      return "Scalar";
    default:
      // date, function, Map, Set, RegExp, ... : opaque leaf
      return "Unknown";
  }
}

/**
 * A human-readable type label for display and error messages only — NOT an
 * identity (mirrors Rust's `reflect_type_name`: never compare names for
 * equality; type identity is the constructor, see `typeIdentityOf`).
 */
export function reflectTypeName(value: unknown): string {
  const kind = kindOf(value);
  if (kind === "class-instance") {
    return className(value as object);
  }
  return kind;
}

/**
 * The TS analogue of Rust's `TypeId` type identity: the value's constructor
 * reference (the one stable identity JS has). `undefined` for primitives'
 * non-object kinds — use `reflectTypeName` for those.
 */
export function typeIdentityOf(value: unknown): (new (...args: never[]) => unknown) | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  return (value as object).constructor as (new (...args: never[]) => unknown) | undefined;
}

/**
 * The key-router `type` processor's key (port of key-router-kernel's
 * `type_key_of`): the scalar kind name for scalars, `"sequence"`/`"map"` for
 * containers, the class name for class instances, `"unknown"` for opaque leaves.
 */
export function typeKeyOf(value: unknown): string {
  switch (reflectRef(value)) {
    case "Sequence":
      return "sequence";
    case "Map":
      return "map";
    case "Scalar":
      return kindOf(value);
    case "Class":
      return className(value as object);
    default:
      return "unknown";
  }
}

/** Metadata about a value's type (port of Rust's `TypeInfo`): display name, identity, kind. */
export interface TypeInfo {
  typeName: string;
  identity: (new (...args: never[]) => unknown) | undefined;
  kind: ReflectKind;
}

/** The `TypeInfo` of a value. */
export function typeInfoOf(value: unknown): TypeInfo {
  return { typeName: reflectTypeName(value), identity: typeIdentityOf(value), kind: reflectRef(value) };
}
