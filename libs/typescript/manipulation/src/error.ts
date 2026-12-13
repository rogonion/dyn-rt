// The module's one closed error vocabulary (ADR 0002), port of
// libs/rust/manipulation/src/error.rs. Adapters translate native failures
// (path parsing, reflection) into these kinds.

import type { ReflectError } from "@dyn-rt/reflect";

export type ManipulationErrorKind = "PathSegmentInvalid" | "ValueAtPathSegmentInvalid" | "ReflectApply";

/** Everything that can go wrong while getting/setting/deleting at a JSONPath. */
export class ManipulationError extends Error {
  readonly kind: ManipulationErrorKind;
  /** Carried (not flattened) for the ReflectApply variant. */
  readonly source: ReflectError | undefined;

  private constructor(kind: ManipulationErrorKind, message: string, source?: ReflectError) {
    super(message);
    this.name = "ManipulationError";
    this.kind = kind;
    this.source = source;
  }

  /** The path (or one of its segments) is structurally invalid — e.g. an empty segment list, an unsupported segment for the value's kind, a slice bound out of range. */
  static pathSegmentInvalid(message: string): ManipulationError {
    return new ManipulationError("PathSegmentInvalid", `path segment invalid: ${message}`);
  }

  /** The value at a path segment is missing or not usable — e.g. a map key that does not exist, an index out of bounds, a nil source. */
  static valueAtPathSegmentInvalid(message: string): ManipulationError {
    return new ManipulationError("ValueAtPathSegmentInvalid", `value at path segment invalid: ${message}`);
  }

  /** Applying the value to set onto the destination failed — manipulation does no conversion, so the value must already match the destination shape. The reflect error is carried as `source`. */
  static reflectApply(source: ReflectError): ManipulationError {
    return new ManipulationError("ReflectApply", `apply failed: ${source.message}`, source);
  }
}
