// One closed error class for the key-router-kernel module (ADR 0002), port of
// libs/rust/runtime/key-router-kernel/src/error.rs. Rust's `#[non_exhaustive]`
// enum becomes a class with a `kind` discriminant plus the variant's payload;
// the Display messages are reproduced verbatim in `message` (Error.message).

import type { MdDirectiveError } from "@dyn-rt/md-directive";
import type { PathRegistryError } from "@dyn-rt/jsonpath";

/** The closed kind union of [`KeyRouterError`] (the Rust enum variants). */
export type KeyRouterErrorKind = "Markdown" | "LookupParse" | "UnknownProcessor" | "UnknownReference" | "Registry" | "NoRouter" | "Payload" | "Adapter";

/** Renders an unknown thrown value the way Rust's `Display` for it would. */
export function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/**
 * Errors raised by the key-router-kernel module. `kind` is the closed
 * discriminant (the Rust enum variants); `detail` carries the variant payload
 * (`message` for most, `processorType` for UnknownProcessor, `key` for
 * UnknownReference, the inner display text for Adapter), and `cause` chains
 * the underlying error for the Adapter variant.
 */
export class KeyRouterError extends Error {
  readonly kind: KeyRouterErrorKind;
  readonly detail: string;
  /** UnknownProcessor only: the unregistered processor `type`. */
  readonly processorType: string | undefined;
  /** UnknownReference only: the lookup key's stable string. */
  readonly key: string | undefined;

  private constructor(kind: KeyRouterErrorKind, detail: string, message: string, fields: { processorType?: string; key?: string; cause?: unknown } = {}) {
    super(message);
    this.name = "KeyRouterError";
    this.kind = kind;
    this.detail = detail;
    this.processorType = fields.processorType;
    this.key = fields.key;
    if (fields.cause !== undefined) {
      this.cause = fields.cause;
    }
  }

  /** The code-cell markdown failed to parse/render. */
  static markdown(message: string): KeyRouterError {
    return new KeyRouterError("Markdown", message, `markdown error: ${message}`);
  }

  /**
   * The lookup payload could not be parsed, lacks a `key`, no lookup
   * directive is addressed to this kernel, or the op path is unknown under
   * `dynrt://key-router-kernel/`.
   */
  static lookupParse(message: string): KeyRouterError {
    return new KeyRouterError("LookupParse", message, `lookup parse error: ${message}`);
  }

  /** The lookup `type` names no registered lookup processor. */
  static unknownProcessor(processorType: string): KeyRouterError {
    return new KeyRouterError("UnknownProcessor", processorType, `unknown lookup processor type: '${processorType}'`, { processorType });
  }

  /** No registered entry matches the lookup `key` under its processor. */
  static unknownReference(key: string): KeyRouterError {
    return new KeyRouterError("UnknownReference", key, `no reference matches key '${key}'`, { key });
  }

  /**
   * A key failed processor canonicalization, or registration collided
   * (duplicate canonical key / name under `FailIfExists`).
   */
  static registry(message: string): KeyRouterError {
    return new KeyRouterError("Registry", message, `registry error: ${message}`);
  }

  /** The kernel was launched without a `KernelRouter` wired (call `wireRouter` after composing the server). */
  static noRouter(): KeyRouterError {
    return new KeyRouterError("NoRouter", "", "key-router-kernel has no router wired (call wire_router)");
  }

  /**
   * A directive body failed to (de)serialize as its declared format, or a
   * resolved directive's URI is not absolute (typed builders in
   * `adapters/directives.ts`, `ResolvedDirective::to_directive`).
   */
  static payload(message: string): KeyRouterError {
    return new KeyRouterError("Payload", message, `directive payload error: ${message}`);
  }

  /** An underlying adapter failed. */
  static adapter(cause: unknown): KeyRouterError {
    const message = errorMessage(cause);
    return new KeyRouterError("Adapter", message, `key-router-kernel adapter failed: ${message}`, { cause });
  }

  /** Rust `From<MdDirectiveError>`: the markdown layer's error maps to the Markdown variant. */
  static fromMdDirectiveError(err: MdDirectiveError): KeyRouterError {
    return KeyRouterError.markdown(err.message);
  }

  /** Rust `From<PathRegistryError>`: the jsonpath layer's error maps to the Registry variant. */
  static fromPathRegistryError(err: PathRegistryError): KeyRouterError {
    return KeyRouterError.registry(err.message);
  }
}

/** `?`-style normalization: a `KeyRouterError` passes through, anything else wraps as Adapter. */
export function toKeyRouterError(err: unknown): KeyRouterError {
  return err instanceof KeyRouterError ? err : KeyRouterError.adapter(err);
}
