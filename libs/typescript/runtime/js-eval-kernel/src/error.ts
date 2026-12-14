// One closed error class for the js-eval-kernel module (ADR 0002/0022). The
// kind union is the closed discriminant (a Rust `#[non_exhaustive]` enum's
// variants as string literals); the Display messages are reproduced verbatim
// in `message` (Error.message).

/** The closed kind union of [`JsEvalKernelError`]. */
export type JsEvalKernelErrorKind = "Eval" | "NoDirective" | "Payload" | "Adapter";

/** Renders an unknown thrown value the way a `Display` impl would. */
export function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Errors raised by the js-eval-kernel module. `kind` is the closed
 * discriminant; `detail` carries the variant payload (the inner message), and
 * `cause` chains the underlying error for the Eval/Adapter variants.
 */
export class JsEvalKernelError extends Error {
  readonly kind: JsEvalKernelErrorKind;
  readonly detail: string;

  private constructor(kind: JsEvalKernelErrorKind, detail: string, message: string, cause?: unknown) {
    super(message);
    this.name = "JsEvalKernelError";
    this.kind = kind;
    this.detail = detail;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The evaluated JS threw (SyntaxError, ReferenceError, a user `throw`, …). */
  static eval(cause: unknown): JsEvalKernelError {
    const message = errorMessage(cause);
    return new JsEvalKernelError("Eval", message, `eval error: ${message}`, cause);
  }

  /** The cell carried no directive addressed to this kernel. */
  static noDirective(message: string): JsEvalKernelError {
    return new JsEvalKernelError("NoDirective", message, `no directive error: ${message}`);
  }

  /** A directive body/shape failed to (de)construct as its declared form (typed directive builders). */
  static payload(message: string): JsEvalKernelError {
    return new JsEvalKernelError("Payload", message, `directive payload error: ${message}`);
  }

  /** An underlying adapter failed. */
  static adapter(cause: unknown): JsEvalKernelError {
    const message = errorMessage(cause);
    return new JsEvalKernelError("Adapter", message, `js-eval-kernel adapter failed: ${message}`, cause);
  }
}

/** `?`-style normalization: a `JsEvalKernelError` passes through, anything else wraps as Adapter. */
export function toJsEvalKernelError(err: unknown): JsEvalKernelError {
  return err instanceof JsEvalKernelError ? err : JsEvalKernelError.adapter(err);
}
