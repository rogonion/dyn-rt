// One closed error class for the jupyter-server module (ADR 0002), port of
// libs/rust/runtime/jupyter-server/src/error.rs. Rust's `Result<T, _>`
// collapses to throwing this class; `message` is the Rust `Display` string
// verbatim.
//
// TS adaptation: the Rust enum becomes a class with a closed `kind` union; the
// variant payloads ride along as `detail` (+ `what` for `NotFound`, `cause`
// for `Adapter`, mirroring Rust's `Error::source`).

/** The closed kind union of [`ServerError`] (Rust enum variants). */
export type ServerErrorKind = "UnknownKernel" | "NotFound" | "Contents" | "Kernel" | "InvalidRequest" | "Adapter";

/** Renders the inner error the way Rust's `Display` for `Box<dyn Error>` would. */
function displayOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/**
 * Errors raised by the jupyter-server module. `message` is the verbatim Rust
 * `Display` output, e.g. `unknown kernel: nope`.
 */
export class ServerError extends Error {
  readonly kind: ServerErrorKind;
  /**
   * The variant payload: `name` for UnknownKernel, `id` for NotFound,
   * `message` for Contents/Kernel/InvalidRequest, the inner display text for
   * Adapter.
   */
  readonly detail: string;
  /** NotFound only: the kind of thing missing (`"kernel"`, `"session"`, `"contents path"`, `"checkpoint"`). */
  readonly what: string | undefined;

  private constructor(kind: ServerErrorKind, detail: string, what?: string, cause?: unknown) {
    super(ServerError.display(kind, detail, what));
    this.name = "ServerError";
    this.kind = kind;
    this.detail = detail;
    this.what = what;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The Rust `Display` rendering of a variant. */
  private static display(kind: ServerErrorKind, detail: string, what: string | undefined): string {
    switch (kind) {
      case "UnknownKernel":
        return `unknown kernel: ${detail}`;
      case "NotFound":
        return `${what} not found: ${detail}`;
      case "Contents":
        return `contents error: ${detail}`;
      case "Kernel":
        return `kernel error: ${detail}`;
      case "InvalidRequest":
        return `invalid request: ${detail}`;
      case "Adapter":
        return `server adapter failed: ${detail}`;
    }
  }

  /** A kernel/kernel-spec name is unknown to the provisioner. */
  static unknownKernel(name: string): ServerError {
    return new ServerError("UnknownKernel", name);
  }

  /** No kernel or session exists with the given id. */
  static notFound(what: string, id: string): ServerError {
    return new ServerError("NotFound", id, what);
  }

  /** A contents path does not exist / is a directory where a file was expected. */
  static contents(message: string): ServerError {
    return new ServerError("Contents", message);
  }

  /** The kernel backend rejected or failed a request. */
  static kernel(message: string): ServerError {
    return new ServerError("Kernel", message);
  }

  /** The request envelope was invalid for the operation. */
  static invalidRequest(message: string): ServerError {
    return new ServerError("InvalidRequest", message);
  }

  /** An underlying adapter failed. */
  static adapter(err: unknown): ServerError {
    return new ServerError("Adapter", displayOf(err), undefined, err);
  }
}

/**
 * Rust `From<JupyterProtocolError> for ServerError` plus `?`-style pass-through:
 * a [`ServerError`] rethrows as-is, anything else wraps as an Adapter error.
 */
export function toServerError(err: unknown): ServerError {
  if (err instanceof ServerError) return err;
  return ServerError.adapter(err);
}
