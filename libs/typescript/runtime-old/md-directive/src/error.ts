// One closed error class for the md-directive module (ADR 0002), port of
// libs/rust/runtime/md-directive/src/error.rs. Rust's `#[non_exhaustive]` enum
// becomes a class with a `kind` discriminant plus the variant's fields; the
// Display messages are reproduced verbatim in the `message` (Error.message).

export type MdDirectiveErrorKind = "Markdown" | "NoBody" | "PayloadParse" | "PayloadSerialize" | "Adapter";

/**
 * Errors raised by the md-directive module. `kind` is the closed discriminant
 * (the Rust enum variants); `uri` / `format` / `detail` carry the variant
 * fields, and `cause` chains the underlying error for the Adapter variant.
 */
export class MdDirectiveError extends Error {
  readonly kind: MdDirectiveErrorKind;
  readonly uri: string | undefined;
  readonly format: string | undefined;
  readonly detail: string | undefined;

  private constructor(kind: MdDirectiveErrorKind, message: string, fields: { uri?: string; format?: string; detail?: string; cause?: unknown } = {}) {
    super(message);
    this.name = "MdDirectiveError";
    this.kind = kind;
    this.uri = fields.uri;
    this.format = fields.format;
    this.detail = fields.detail;
    if (fields.cause !== undefined) {
      this.cause = fields.cause;
    }
  }

  /** The code-cell markdown failed to parse. */
  static markdown(message: string): MdDirectiveError {
    return new MdDirectiveError("Markdown", `markdown error: ${message}`, { detail: message });
  }

  /** A payload operation was attempted on a pure-URI directive (no body). */
  static noBody(uri: string): MdDirectiveError {
    return new MdDirectiveError("NoBody", `pure-URI directive ${uri} has no body to read`, { uri });
  }

  /** A body could not be parsed as its declared format into the typed shape. */
  static payloadParse(format: string, message: string): MdDirectiveError {
    return new MdDirectiveError("PayloadParse", `payload parse error (${format}): ${message}`, { format, detail: message });
  }

  /** A typed shape could not be serialized as the declared format. */
  static payloadSerialize(format: string, message: string): MdDirectiveError {
    return new MdDirectiveError("PayloadSerialize", `payload serialize error (${format}): ${message}`, { format, detail: message });
  }

  /** An underlying adapter failed. */
  static adapter(cause: unknown): MdDirectiveError {
    const message = cause instanceof Error ? cause.message : String(cause);
    return new MdDirectiveError("Adapter", `md-directive adapter failed: ${message}`, { detail: message, cause });
  }
}
