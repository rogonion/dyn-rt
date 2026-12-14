// One closed error class for the fn-kernel module (ADR 0002), port of
// libs/rust/runtime/fn-kernel/src/error.rs. Rust's `#[non_exhaustive]` enum
// becomes a class with a `kind` discriminant plus the variant's fields; the
// Display messages are reproduced verbatim in `message` (Error.message).

import type { MdDirectiveError } from "@dyn-rt/md-directive";

/** The closed kind union of [`FnKernelError`] (the Rust enum variants). */
export type FnKernelErrorKind = "Markdown" | "InvokeParse" | "UnknownFn" | "ArgError" | "CtxError" | "Payload" | "FnFailed" | "Adapter";

/** Renders an unknown thrown value the way Rust's `Display` for it would. */
export function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Errors raised by the fn-kernel module. `kind` is the closed discriminant
 * (the Rust enum variants); `detail` carries the variant payload (`message`
 * for most, `name` for UnknownFn/FnFailed, the inner display text for
 * Adapter), and `cause` chains the underlying error for the Adapter variant.
 */
export class FnKernelError extends Error {
  readonly kind: FnKernelErrorKind;
  readonly detail: string;
  /** UnknownFn/FnFailed only: the registered fn name. */
  readonly fnName: string | undefined;

  private constructor(kind: FnKernelErrorKind, detail: string, message: string, fnName?: string, cause?: unknown) {
    super(message);
    this.name = "FnKernelError";
    this.kind = kind;
    this.detail = detail;
    this.fnName = fnName;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The code-cell markdown failed to parse. */
  static markdown(message: string): FnKernelError {
    return new FnKernelError("Markdown", message, `markdown error: ${message}`);
  }

  /**
   * The invoke directive's payload could not be parsed as its declared
   * format, or lacks `fn_name` / a well-shaped `arguments` table. Also: no
   * directive addressed to this kernel in the cell, or an unknown op path
   * under `dynrt://fn-kernel/`.
   */
  static invokeParse(message: string): FnKernelError {
    return new FnKernelError("InvokeParse", message, `invoke parse error: ${message}`);
  }

  /** No function is registered under this name. */
  static unknownFn(name: string): FnKernelError {
    return new FnKernelError("UnknownFn", name, `unknown fn: ${name}`, name);
  }

  /** An argument could not be resolved (unknown type, missing field, bad nested invocation). */
  static argError(message: string): FnKernelError {
    return new FnKernelError("ArgError", message, `argument error: ${message}`);
  }

  /** A ctx directive failed (missing key/value, key not present, …). */
  static ctxError(message: string): FnKernelError {
    return new FnKernelError("CtxError", message, `ctx error: ${message}`);
  }

  /** A directive body failed to (de)serialize as its declared format (typed directive builders). */
  static payload(message: string): FnKernelError {
    return new FnKernelError("Payload", message, `directive payload error: ${message}`);
  }

  /** A registered function returned an error. */
  static fnFailed(name: string, message: string): FnKernelError {
    return new FnKernelError("FnFailed", message, `fn '${name}' failed: ${message}`, name);
  }

  /** An underlying adapter failed. */
  static adapter(cause: unknown): FnKernelError {
    const message = errorMessage(cause);
    return new FnKernelError("Adapter", message, `fn-kernel adapter failed: ${message}`, undefined, cause);
  }

  /** Rust `From<MdDirectiveError>`: the markdown layer's error maps to the Markdown variant. */
  static fromMdDirectiveError(err: MdDirectiveError): FnKernelError {
    return FnKernelError.markdown(err.message);
  }
}

/** `?`-style normalization: an `FnKernelError` passes through, anything else wraps as Adapter. */
export function toFnKernelError(err: unknown): FnKernelError {
  return err instanceof FnKernelError ? err : FnKernelError.adapter(err);
}
