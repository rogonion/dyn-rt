// One closed error class for the jupyter-client module (ADR 0002), port of
// libs/rust/runtime/jupyter-client/src/error.rs. Rust's `Result<T, _>`
// collapses to throwing this class; `message` is the Rust `Display` string
// verbatim.
//
// TS adaptation: the Rust enum becomes a class with a closed `kind` union;
// the variant payloads ride along as `detail` (`msg` for Server/Protocol,
// `msg_type` for NoReply, the inner error's display text for Adapter) plus
// `cause` for Adapter (mirroring Rust's `Error::source`).

import { JupyterProtocolError } from "@dyn-rt/jupyter-protocol";
import { ServerError } from "@dyn-rt/jupyter-server";

/** The closed kind union of [`ClientError`] (Rust enum variants). */
export type ClientErrorKind = "Server" | "Protocol" | "NoReply" | "Adapter";

/** Renders the inner error the way Rust's `Display` for `Box<dyn Error>` would. */
function displayOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/**
 * Errors raised by the jupyter-client module. `message` is the verbatim Rust
 * `Display` output, e.g. `no reply for execute_reply`.
 */
export class ClientError extends Error {
  readonly kind: ClientErrorKind;
  /**
   * The variant payload: the `message` string for Server/Protocol, the
   * `msg_type` string for NoReply, the inner error's display text for
   * Adapter.
   */
  readonly detail: string;

  private constructor(kind: ClientErrorKind, detail: string, cause?: unknown) {
    super(ClientError.display(kind, detail));
    this.name = "ClientError";
    this.kind = kind;
    this.detail = detail;
    if (cause !== undefined) {
      this.cause = cause;
    }
  }

  /** The Rust `Display` rendering of a variant. */
  private static display(kind: ClientErrorKind, detail: string): string {
    switch (kind) {
      case "Server":
        return `server error: ${detail}`;
      case "Protocol":
        return `protocol error: ${detail}`;
      case "NoReply":
        return `no reply for ${detail}`;
      case "Adapter":
        return `client adapter failed: ${detail}`;
    }
  }

  /** The server side rejected the call. */
  static server(message: string): ClientError {
    return new ClientError("Server", message);
  }

  /** Building or reading a protocol message failed. */
  static protocol(message: string): ClientError {
    return new ClientError("Protocol", message);
  }

  /** No reply arrived on the channel (e.g. kernel not connected). */
  static noReply(msgType: string): ClientError {
    return new ClientError("NoReply", msgType);
  }

  /** An underlying adapter failed. */
  static adapter(err: unknown): ClientError {
    return new ClientError("Adapter", displayOf(err), err);
  }
}

/**
 * Rust's `From<ServerError>` / `From<JupyterProtocolError>` impls plus
 * `?`-style pass-through: a [`ClientError`] rethrows as-is, a
 * [`ServerError`] wraps as Server, a [`JupyterProtocolError`] as Protocol,
 * anything else as an Adapter error.
 */
export function toClientError(err: unknown): ClientError {
  if (err instanceof ClientError) return err;
  if (err instanceof ServerError) return ClientError.server(err.message);
  if (err instanceof JupyterProtocolError) return ClientError.protocol(err.message);
  return ClientError.adapter(err);
}
