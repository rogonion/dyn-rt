// One closed error class for the md-uri-router-kernel module (ADR 0002), port
// of libs/rust/runtime/md-uri-router-kernel/src/error.rs. Rust's
// `#[non_exhaustive]` enum becomes a class with a closed `kind` discriminant
// (the variant names) plus the variant's fields; the `Display` impl becomes
// the `message` computed in the constructor (using `debugStr` from @dyn-rt/uri
// for the Rust `{:?}` quoting). Rust `Result<T, MdUriRouterKernelError>` ->
// throw / catch this class.

import type { MdDirectiveError } from "@dyn-rt/md-directive";
import type { UriPatternError } from "@dyn-rt/uri-matcher";
import { debugStr } from "@dyn-rt/uri";

/** The closed set of error kinds (the Rust enum variants, `#[non_exhaustive]`). */
export type MdUriRouterKernelErrorKind = "Markdown" | "NoMatchingKernel" | "SelfRoute" | "InvalidPattern" | "InvalidRegistration" | "Adapter";

/** Renders an unknown thrown value the way Rust's `{err}` Display would. */
function displayOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/** Builds the `Display` message for a variant + payload (port of `fmt::Display`). */
function messageFor(kind: MdUriRouterKernelErrorKind, detail: string, value: string | undefined): string {
  switch (kind) {
    case "Markdown":
      return `markdown error: ${detail}`;
    case "NoMatchingKernel":
      return `no kernel matches the cell: ${detail}`;
    case "SelfRoute":
      return `md-uri-router-kernel cannot route to its own spec: ${detail}`;
    case "InvalidPattern":
      return `invalid uri pattern ${debugStr(value ?? "")}: ${detail}`;
    case "InvalidRegistration":
      return `invalid registry registration: ${detail}`;
    case "Adapter":
      return `md-uri-router-kernel adapter failed: ${detail}`;
  }
}

/**
 * Errors raised by the md-uri-router-kernel module. `kind` is the Rust variant
 * name; `detail` carries the variant's `message`/`name` field (the `message`
 * of `InvalidPattern`); `value` carries `InvalidPattern`'s pattern string;
 * `Adapter` chains the underlying cause (Rust's `Error::source`).
 */
export class MdUriRouterKernelError extends Error {
  readonly kind: MdUriRouterKernelErrorKind;
  /** The variant payload rendered into the Display message. */
  readonly detail: string;
  /** InvalidPattern only: the offending pattern string (the Rust `value` field). */
  readonly value: string | undefined;

  private constructor(kind: MdUriRouterKernelErrorKind, detail: string, value?: string, cause?: unknown) {
    super(messageFor(kind, detail, value));
    this.name = "MdUriRouterKernelError";
    this.kind = kind;
    this.detail = detail;
    this.value = value;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The code-cell markdown failed to parse/render. */
  static markdown(message: string): MdUriRouterKernelError {
    return new MdUriRouterKernelError("Markdown", message);
  }

  /**
   * No kernel could be resolved: the cell has no (un-stamped) directive, or
   * no registry entry matches the first un-stamped directive's URI + format.
   */
  static noMatchingKernel(message: string): MdUriRouterKernelError {
    return new MdUriRouterKernelError("NoMatchingKernel", message);
  }

  /** The resolved kernel is the router's own spec — routing there would recurse. */
  static selfRoute(name: string): MdUriRouterKernelError {
    return new MdUriRouterKernelError("SelfRoute", name);
  }

  /** A uri pattern string failed to parse (registry registration). */
  static invalidPattern(value: string, message: string): MdUriRouterKernelError {
    return new MdUriRouterKernelError("InvalidPattern", message, value);
  }

  /** A registry registration declared neither a uri pattern nor a format. */
  static invalidRegistration(message: string): MdUriRouterKernelError {
    return new MdUriRouterKernelError("InvalidRegistration", message);
  }

  /** An underlying adapter failed. */
  static adapter(cause: unknown): MdUriRouterKernelError {
    return new MdUriRouterKernelError("Adapter", displayOf(cause), undefined, cause);
  }

  /** Rust `From<MdDirectiveError>`: wraps as `Markdown` with the inner Display. */
  static fromMdDirectiveError(err: MdDirectiveError): MdUriRouterKernelError {
    return MdUriRouterKernelError.markdown(err.message);
  }

  /** Rust `From<UriPatternError>`: wraps as `InvalidPattern` with an empty value. */
  static fromUriPatternError(err: UriPatternError): MdUriRouterKernelError {
    return MdUriRouterKernelError.invalidPattern("", err.message);
  }
}
