// One closed error class for the jupyter-protocol module (ADR 0002), port of
// libs/rust/runtime/jupyter-protocol/src/error.rs. Rust's `Result<T, _>`
// collapses to throwing this class; `message` is the Rust `Display` string
// verbatim.

/** The closed kind union of [`JupyterProtocolError`] (Rust enum variants). */
export type JupyterProtocolErrorKind = "Codec" | "InvalidNotebook" | "InvalidEnvelope" | "UnknownMessageType" | "Adapter";

/** Renders the inner error the way Rust's `Display` for `Box<dyn Error>` would. */
function displayOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/**
 * Errors raised by the jupyter-protocol module. `message` is the verbatim
 * Rust `Display` output, e.g. `jupyter codec failed: invalid JSON: …`.
 */
export class JupyterProtocolError extends Error {
  readonly kind: JupyterProtocolErrorKind;
  /** The variant payload: the `message` / `msg_type` string (Adapter: the inner error's display text). */
  readonly detail: string;

  private constructor(kind: JupyterProtocolErrorKind, detail: string, cause?: unknown) {
    super(JupyterProtocolError.display(kind, detail));
    this.name = "JupyterProtocolError";
    this.kind = kind;
    this.detail = detail;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The Rust `Display` rendering of a variant. */
  private static display(kind: JupyterProtocolErrorKind, detail: string): string {
    switch (kind) {
      case "Codec":
        return `jupyter codec failed: ${detail}`;
      case "InvalidNotebook":
        return `invalid notebook document: ${detail}`;
      case "InvalidEnvelope":
        return `invalid envelope: ${detail}`;
      case "UnknownMessageType":
        return `unknown jupyter msg_type: ${detail}`;
      case "Adapter":
        return `jupyter adapter failed: ${detail}`;
    }
  }

  /** (De)serializing a notebook or envelope to/from its wire form failed. */
  static codec(message: string): JupyterProtocolError {
    return new JupyterProtocolError("Codec", message);
  }

  /** The notebook document is not a valid nbformat v4 tree. */
  static invalidNotebook(message: string): JupyterProtocolError {
    return new JupyterProtocolError("InvalidNotebook", message);
  }

  /** The envelope is missing a required field or has a bad shape. */
  static invalidEnvelope(message: string): JupyterProtocolError {
    return new JupyterProtocolError("InvalidEnvelope", message);
  }

  /** A `msg_type` outside the known vocabulary was dispatched. */
  static unknownMessageType(msgType: string): JupyterProtocolError {
    return new JupyterProtocolError("UnknownMessageType", msgType);
  }

  /** An underlying adapter failed. */
  static adapter(err: unknown): JupyterProtocolError {
    return new JupyterProtocolError("Adapter", displayOf(err), err);
  }
}
