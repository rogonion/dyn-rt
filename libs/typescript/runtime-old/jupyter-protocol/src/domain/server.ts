// jupyter-protocol domain, server side (ADR 0018), port of
// libs/rust/runtime/jupyter-protocol/src/domain/server.rs: the Jupyter
// Messaging Protocol 5.4 wire types — [`Channel`], [`Header`], [`Envelope`],
// [`Message`], the [`MSG`] vocabulary — the `execute_request` content view
// ([`ExecuteRequest`]: a kernel receives only code + cell_id + flags), and
// the [`EnvelopeSigner`] port. No JSON library is named here; wire
// (de)serialization is an adapters concern.
//
// TS adaptations: Rust enums become const objects + string-union types, and
// `Box<dyn Reflect>` envelope content becomes `content: unknown` (a JSON
// value). `Option` in wire/tree shapes is `null` (JSON-native, matches serde);
// `Option` at function boundaries is `| undefined`.

import type { EntityMap } from "./nbformat.ts";

/** The protocol version this module implements. */
export const PROTOCOL_VERSION = "5.4";

// ---------------------------------------------------------------------------
// wire: channels, envelope, message
// ---------------------------------------------------------------------------

/**
 * The five logical channels a jupyter wire connection multiplexes. The const
 * object values ARE the wire names, so `channelAsStr` is the identity mapping.
 */
export const Channel = {
  /** Request/reply channel for kernel control messages. */
  Shell: "shell",
  /** Broadcast channel for execution output and status. */
  Iopub: "iopub",
  /** Channel for `input()` prompts from the kernel to the client. */
  Stdin: "stdin",
  /** Control channel (shutdown, interrupt, kernel info) — separate from shell. */
  Control: "control",
  /** Heartbeat channel (raw echo, keeps the connection alive). */
  Heartbeat: "heartbeat",
} as const;

/** The five logical channels a jupyter wire connection multiplexes (wire names). */
export type Channel = (typeof Channel)[keyof typeof Channel];

/** All channels, in wire order. */
export const CHANNEL_ALL: Channel[] = [Channel.Shell, Channel.Iopub, Channel.Stdin, Channel.Control, Channel.Heartbeat];

/** The wire name of the channel. */
export function channelAsStr(channel: Channel): string {
  return channel;
}

/** The message header: identity + type of a wire message. */
export interface Header {
  /** Unique message id (UUID string on the wire). */
  msgId: string;
  /** Client session id. */
  session: string;
  /** Username of the sender. */
  username: string;
  /** ISO 8601 timestamp of when the message was created. */
  date: string;
  /** The message type (see the [`MSG`] vocabulary). */
  msgType: string;
  /** Protocol version, [`PROTOCOL_VERSION`]. */
  version: string;
}

/**
 * The wire envelope: the parts of a jupyter message that are signed and
 * framed identically on every channel.
 */
export interface Envelope {
  /** This message's header. */
  header: Header;
  /** The header of the message this one replies to (`null` for requests). */
  parentHeader: Header | null;
  /** Per-message metadata (free-form; the dyn-rt core never requires it). */
  metadata: EntityMap;
  /** The message-type-specific content (a JSON value). */
  content: unknown;
  /** Binary buffers (e.g. image payloads), sent out-of-band. */
  buffers: Uint8Array[];
}

/** A full wire message: an envelope tagged with the channel it travels on. */
export interface Message {
  /** The envelope. */
  envelope: Envelope;
  /** The channel this message was sent/received on. */
  channel: Channel;
}

/**
 * The `msg_type` vocabulary of the protocol (5.4) — the Rust `msg` module as
 * a const object.
 */
export const MSG = {
  KERNEL_INFO_REQUEST: "kernel_info_request",
  KERNEL_INFO_REPLY: "kernel_info_reply",
  EXECUTE_REQUEST: "execute_request",
  EXECUTE_REPLY: "execute_reply",
  STREAM: "stream",
  DISPLAY_DATA: "display_data",
  EXECUTE_RESULT: "execute_result",
  ERROR: "error",
  STATUS: "status",
  INPUT_REQUEST: "input_request",
  INPUT_REPLY: "input_reply",
  COMPLETE_REQUEST: "complete_request",
  COMPLETE_REPLY: "complete_reply",
  INSPECT_REQUEST: "inspect_request",
  INSPECT_REPLY: "inspect_reply",
  IS_COMPLETE_REQUEST: "is_complete_request",
  IS_COMPLETE_REPLY: "is_complete_reply",
  COMM_OPEN: "comm_open",
  COMM_MSG: "comm_msg",
  COMM_CLOSE: "comm_close",
  SHUTDOWN_REQUEST: "shutdown_request",
  SHUTDOWN_REPLY: "shutdown_reply",
  INTERRUPT_REQUEST: "interrupt_request",
  INTERRUPT_REPLY: "interrupt_reply",
} as const;

/** A known `msg_type` string (the [`MSG`] vocabulary values). */
export type MsgType = (typeof MSG)[keyof typeof MSG];

// ---------------------------------------------------------------------------
// execute_request content: code + cell_id + flags — nothing else reaches a kernel
// ---------------------------------------------------------------------------

/** Well-known `execute_request` content keys (protocol 5.4) — the Rust `exec` module. */
export const EXEC = {
  CODE: "code",
  CELL_ID: "cell_id",
  SILENT: "silent",
  STORE_HISTORY: "store_history",
  USER_EXPRESSIONS: "user_expressions",
  ALLOW_STDIN: "allow_stdin",
  STOP_ON_ERROR: "stop_on_error",
} as const;

/**
 * The parsed `execute_request` content — the kernel's complete input: the
 * code string, the cell id, and the execution flags. See
 * `parseExecuteRequest` in the application layer.
 */
export interface ExecuteRequest {
  /** The code to execute (for a dyn-rt kernel: markdown carrying directives). */
  code: string;
  /** The standardized cell id (5.4); `null` for ad-hoc code. */
  cellId: string | null;
  /** Execute without broadcasting on iopub. */
  silent: boolean;
  /** Record in the notebook's execution history. */
  storeHistory: boolean;
  /** `user_expressions` map (client-side evaluated expressions). */
  userExpressions: EntityMap;
  /** Allow the kernel to prompt on the stdin channel. */
  allowStdin: boolean;
  /** Stop execution of queued cells on error. */
  stopOnError: boolean;
}

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/**
 * PORT: envelope signing. The default is `UnsignedSigner` in the application
 * layer; a HMAC adapter for real wire transports would live in `adapters/`.
 */
export interface EnvelopeSigner {
  /**
   * Computes the signature over the serialized envelope parts
   * (header, parent_header, metadata, content, buffers).
   */
  signature(parts: Uint8Array[]): string;

  /** Verifies a signature over the serialized envelope parts. */
  verify(parts: Uint8Array[], signature: string): boolean;
}
