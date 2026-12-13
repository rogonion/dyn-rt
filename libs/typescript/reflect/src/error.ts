// Closed error vocabulary for the reflect module (port of
// libs/rust/reflect/src/error.rs). Non-exhaustive by convention: consumers
// switch on `kind` with a catch-all so new variants are not breaking changes.

export type ReflectErrorKind = "UnsupportedOperation" | "KeyNotFound" | "IndexOutOfBounds" | "ShapeMismatch" | "InnerBorrowFailed" | "InnerNotProvided" | "UnknownVariant" | "DeserializationFailed";

/**
 * Reflect errors as a class with a `kind` discriminant plus the variant's
 * fields (the TS analogue of Rust's `#[non_exhaustive]` enum).
 */
export class ReflectError extends Error {
  readonly kind: ReflectErrorKind;
  readonly operation: string | undefined;
  readonly typeName: string | undefined;
  readonly key: string | undefined;
  readonly index: number | undefined;
  readonly length: number | undefined;
  readonly target: string | undefined;
  readonly source: string | undefined;
  readonly variant: string | undefined;
  readonly detail: string | undefined;

  private constructor(
    kind: ReflectErrorKind,
    message: string,
    fields: Partial<{
      operation: string;
      typeName: string;
      key: string;
      index: number;
      length: number;
      target: string;
      source: string;
      variant: string;
      detail: string;
    }> = {},
  ) {
    super(message);
    this.name = "ReflectError";
    this.kind = kind;
    this.operation = fields.operation;
    this.typeName = fields.typeName;
    this.key = fields.key;
    this.index = fields.index;
    this.length = fields.length;
    this.target = fields.target;
    this.source = fields.source;
    this.variant = fields.variant;
    this.detail = fields.detail;
  }

  /** The operation does not exist for this type or shape. */
  static unsupportedOperation(operation: string, typeName: string): ReflectError {
    return new ReflectError("UnsupportedOperation", `unsupported operation '${operation}' for type '${typeName}'`, { operation, typeName });
  }

  /** The key (or field name) does not exist in the keyed value. */
  static keyNotFound(key: string, typeName: string): ReflectError {
    return new ReflectError("KeyNotFound", `key '${key}' not found in type '${typeName}'`, { key, typeName });
  }

  /** The index is beyond the sequence bounds. */
  static indexOutOfBounds(index: number, length: number, typeName: string): ReflectError {
    return new ReflectError("IndexOutOfBounds", `index ${index} out of bounds for length ${length} in type '${typeName}'`, { index, length, typeName });
  }

  /** `reflectApply` was called between values whose shapes do not match. */
  static shapeMismatch(operation: string, target: string, source: string): ReflectError {
    return new ReflectError("ShapeMismatch", `shape mismatch in '${operation}': target '${target}', source '${source}'`, { operation, target, source });
  }

  /** The inner value of an indirection could not be borrowed. */
  static innerBorrowFailed(typeName: string): ReflectError {
    return new ReflectError("InnerBorrowFailed", `failed to borrow inner value of type '${typeName}'`, { typeName });
  }

  /** The indirection did not provide an inner value (implementation bug). */
  static innerNotProvided(typeName: string): ReflectError {
    return new ReflectError("InnerNotProvided", `indirection of type '${typeName}' did not provide an inner value`, { typeName });
  }

  /** The enum does not have a variant with this name. */
  static unknownVariant(variant: string, typeName: string): ReflectError {
    return new ReflectError("UnknownVariant", `unknown variant '${variant}' for type '${typeName}'`, { variant, typeName });
  }

  /** Text could not be deserialized into a reflect-able value tree (the `adapters/extensions/deser` helpers). */
  static deserializationFailed(message: string): ReflectError {
    return new ReflectError("DeserializationFailed", `deserialization failed: ${message}`, { detail: message });
  }
}
