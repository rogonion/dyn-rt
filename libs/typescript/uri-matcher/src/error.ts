//! One closed error class for the uri-matcher module (ADR 0002), port of
//! libs/rust/uri-matcher/src/error.rs. Rust `enum UriPatternError` -> a single
//! `UriPatternError` class with a `kind` discriminant (the variant name) plus
//! the variant's fields (`value`, `component`); the `Display` impl becomes
//! the `message` computed in the constructor (using `debugStr` from
//! @dyn-rt/uri for the Rust `{:?}` quoting). Rust `Result<T, UriPatternError>`
//! -> throw / catch `UriPatternError`.

import { debugStr } from "@dyn-rt/uri";

/** The closed set of error kinds (the Rust enum variants, `#[non_exhaustive]`). */
export type UriPatternErrorKind = "InvalidScheme" | "InvalidChunk" | "InvalidSegment" | "InvalidQueryOrFragment" | "Adapter";

/** The fields carried by the variants that have them. */
export interface UriPatternErrorFields {
  /** The offending pattern piece (`value` in Rust). */
  value?: string;
  /** The chunk component name (`component` of `InvalidChunk`: authority / opaque / segment). */
  component?: string;
  /** Free-form detail (only `Adapter`, replacing the boxed source error). */
  detail?: string;
}

/** Builds the `Display` message for a variant + fields (port of `fmt::Display`). */
function messageFor(kind: UriPatternErrorKind, fields: UriPatternErrorFields): string {
  const value = fields.value ?? "";
  switch (kind) {
    case "InvalidScheme":
      return `invalid pattern scheme (expected scheme or '*'): ${debugStr(value)}`;
    case "InvalidChunk":
      return `invalid ${fields.component ?? ""} chunk: ${debugStr(value)}`;
    case "InvalidSegment":
      return `invalid path segment pattern: ${debugStr(value)}`;
    case "InvalidQueryOrFragment":
      return `invalid pattern query/fragment: ${debugStr(value)}`;
    case "Adapter":
      return `uri-matcher adapter failed: ${fields.detail ?? ""}`;
  }
}

/**
 * The one error type thrown while parsing a URI pattern. `kind` is the Rust
 * variant name; `message` matches the Rust `Display` output exactly.
 */
export class UriPatternError extends Error {
  readonly kind: UriPatternErrorKind;
  readonly value: string | undefined;
  readonly component: string | undefined;

  constructor(kind: UriPatternErrorKind, fields: UriPatternErrorFields = {}) {
    super(messageFor(kind, fields));
    this.name = "UriPatternError";
    this.kind = kind;
    this.value = fields.value;
    this.component = fields.component;
    // `Adapter` carries the underlying cause, like Rust's `Error::source()`.
    if (kind === "Adapter" && fields.detail !== undefined) {
      (this as { cause?: unknown }).cause = fields.detail;
    }
  }
}
