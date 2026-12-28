// jupyter-protocol application, server side, port of
// libs/rust/runtime/jupyter-protocol/src/application/server.rs: message
// ids/dates/headers, envelope reply construction, `execute_request` parsing,
// and the default unsigned signer. Explicit, linear logic per ADR 0005.

import { asMap, scalarBool, scalarString } from "@dyn-rt/reflect";
import { Channel, EXEC, MSG, PROTOCOL_VERSION } from "../domain/server.ts";
import type { Envelope, EnvelopeSigner, ExecuteRequest, Header, Message } from "../domain/server.ts";
import type { EntityMap } from "../domain/nbformat.ts";
import { JupyterProtocolError } from "../error.ts";

// ---------------------------------------------------------------------------
// ids, dates, headers
// ---------------------------------------------------------------------------

// Rust `static MSG_COUNTER: AtomicU64` — JS is single-threaded, a module
// counter has the same semantics.
let msgCounter = 0;

/**
 * Generates a unique message id for the in-process transport. Wire adapters
 * may substitute UUIDs; uniqueness is the only contract. Rust
 * `format!("msg-{n:016x}")`.
 */
export function newMsgId(): string {
  const n = msgCounter;
  msgCounter += 1;
  return `msg-${n.toString(16).padStart(16, "0")}`;
}

/**
 * Current time as an ISO 8601 / RFC 3339 UTC timestamp (no chrono in the
 * domain; civil-from-days conversion is the standard explicit algorithm).
 */
export function systemDateIso8601(): string {
  // Rust: SystemTime::now().duration_since(UNIX_EPOCH).map(as_secs).unwrap_or(0)
  const secs = Math.max(0, Math.floor(Date.now() / 1000));
  const days = Math.floor(secs / 86_400);
  const secsOfDay = secs % 86_400;
  const hour = Math.floor(secsOfDay / 3_600);
  const min = Math.floor((secsOfDay % 3_600) / 60);
  const sec = secsOfDay % 60;
  const [y, m, d] = civilFromDays(days);
  return `${String(y).padStart(4, "0")}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}T${String(hour).padStart(2, "0")}:${String(min).padStart(2, "0")}:${String(sec).padStart(2, "0")}Z`;
}

/**
 * Days since 1970-01-01 -> [year, month, day], proleptic Gregorian. Exact port
 * of the Rust `civil_from_days` (Howard Hinnant's algorithm); `/` below is
 * truncating integer division like Rust's i64/u64 division.
 */
function civilFromDays(z: number): [number, number, number] {
  const zz = z + 719_468;
  const era = Math.trunc((zz >= 0 ? zz : zz - 146_096) / 146_097);
  const doe = zz - era * 146_097; // day of era, [0, 146096]
  const yoe = Math.trunc((doe - Math.trunc(doe / 1_460) + Math.trunc(doe / 36_524) - Math.trunc(doe / 146_096)) / 365); // year of era, [0, 399]
  const y = yoe + era * 400;
  const doy = doe - (365 * yoe + Math.trunc(yoe / 4) - Math.trunc(yoe / 100)); // day of year, [0, 365]
  const mp = Math.trunc((5 * doy + 2) / 153); // month index, [0, 11]
  const d = doy - Math.trunc((153 * mp + 2) / 5) + 1; // day, [1, 31]
  const m = mp < 10 ? mp + 3 : mp - 9; // month, [1, 12]
  return [m <= 2 ? y + 1 : y, m, d];
}

/** Builds a fresh request header for `msgType` in `session`. */
export function newHeader(msgType: string, session: string, username: string): Header {
  return {
    msgId: newMsgId(),
    session,
    username,
    date: systemDateIso8601(),
    msgType,
    version: PROTOCOL_VERSION,
  };
}

/**
 * Builds a reply envelope to `parent`: same session, `parentHeader` set to
 * the parent's header, fresh msg id, empty metadata/buffers.
 */
export function replyEnvelope(parent: Envelope, msgType: string, content: unknown): Envelope {
  return {
    header: {
      msgId: newMsgId(),
      session: parent.header.session,
      username: parent.header.username,
      date: systemDateIso8601(),
      msgType,
      version: PROTOCOL_VERSION,
    },
    parentHeader: parent.header,
    metadata: {},
    content,
    buffers: [],
  };
}

// ---------------------------------------------------------------------------
// execute_request: the kernel's complete input is code + cell_id + flags
// ---------------------------------------------------------------------------

/**
 * Builds a shell `execute_request` message (the inverse of
 * [`parseExecuteRequest`]) — the one request type clients send to run a cell.
 */
export function executeRequest(code: string, cellId: string | null, session: string, username: string): Message {
  const content: EntityMap = {
    [EXEC.CODE]: code,
    [EXEC.CELL_ID]: cellId,
    [EXEC.SILENT]: false,
    [EXEC.STORE_HISTORY]: true,
    [EXEC.USER_EXPRESSIONS]: {},
    [EXEC.ALLOW_STDIN]: true,
    [EXEC.STOP_ON_ERROR]: true,
  };
  return {
    envelope: {
      header: newHeader(MSG.EXECUTE_REQUEST, session, username),
      parentHeader: null,
      metadata: {},
      content,
      buffers: [],
    },
    channel: Channel.Shell,
  };
}

/** Builds a shell `kernel_info_request` message. */
export function kernelInfoRequest(session: string, username: string): Message {
  return {
    envelope: {
      header: newHeader(MSG.KERNEL_INFO_REQUEST, session, username),
      parentHeader: null,
      metadata: {},
      content: {},
      buffers: [],
    },
    channel: Channel.Shell,
  };
}

/**
 * Parses an `execute_request` content map into an [`ExecuteRequest`].
 * Protocol defaults: `silent=false`, `store_history=true`, `allow_stdin=true`,
 * `stop_on_error=true`, `user_expressions={}`; `cell_id` is optional (5.4)
 * and reads as `null` when absent.
 */
export function parseExecuteRequest(content: EntityMap): ExecuteRequest {
  const code = scalarString(content[EXEC.CODE]);
  if (code === undefined) {
    throw JupyterProtocolError.invalidEnvelope(`execute_request content is missing the "${EXEC.CODE}" string`);
  }
  const cellId = scalarString(content[EXEC.CELL_ID]) ?? null;
  const silent = boolProp(content, EXEC.SILENT, false);
  const storeHistory = boolProp(content, EXEC.STORE_HISTORY, true);
  const allowStdin = boolProp(content, EXEC.ALLOW_STDIN, true);
  const stopOnError = boolProp(content, EXEC.STOP_ON_ERROR, true);
  const userExpressions = asMap(content[EXEC.USER_EXPRESSIONS]) ?? {};
  return { code, cellId, silent, storeHistory, userExpressions, allowStdin, stopOnError };
}

/** Rust `bool_prop`: the bool scalar when present and a bool, else `default`. */
function boolProp(map: EntityMap, key: string, defaultValue: boolean): boolean {
  return scalarBool(map[key]) ?? defaultValue;
}

// ---------------------------------------------------------------------------
// default signer (in-process: envelopes are not signed)
// ---------------------------------------------------------------------------

/**
 * The default [`EnvelopeSigner`] for in-process transports: empty signature,
 * verify always succeeds. A HMAC adapter for real wire transports would live
 * in `adapters/`.
 */
export class UnsignedSigner implements EnvelopeSigner {
  signature(_parts: Uint8Array[]): string {
    return "";
  }

  verify(_parts: Uint8Array[], _signature: string): boolean {
    return true;
  }
}
