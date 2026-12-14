// The module's closed error vocabulary (port of
// libs/rust/comrak-markdown/src/error.rs).

export type MarkdownErrorKind = "Parse" | "Render" | "Adapter";

/** Everything that can go wrong parsing/rendering markdown. */
export class MarkdownError extends Error {
  readonly kind: MarkdownErrorKind;

  private constructor(kind: MarkdownErrorKind, message: string) {
    super(message);
    this.name = "MarkdownError";
    this.kind = kind;
  }

  static parse(message: string): MarkdownError {
    return new MarkdownError("Parse", `parse failed: ${message}`);
  }

  static render(message: string): MarkdownError {
    return new MarkdownError("Render", `render failed: ${message}`);
  }

  /** A failure inside the underlying parser adapter. */
  static adapter(message: string): MarkdownError {
    return new MarkdownError("Adapter", `adapter failed: ${message}`);
  }
}
