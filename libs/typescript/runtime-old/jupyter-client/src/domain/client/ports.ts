// jupyter-client domain, client side (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client/src/domain/client/ports.rs: the
// transport port — how the client reaches a jupyter server. The in-process
// adapter drives `@dyn-rt/jupyter-server` directly; a wire (WS/REST/ZMQ)
// adapter later implements the same port.
//
// TS adaptations:
// - Rust traits -> interfaces; `Result<T, ClientError>` -> return `T`, throw
//   `ClientError` (so no error type appears in the signatures).
// - Rust `Option<T>` at boundaries -> `T | undefined`.
// - Rust default trait methods on the composite `Client` port (`ctx`,
//   `open_session`, `kernel_info`, `execute`) become the free functions
//   `clientCtx` / `clientOpenSession` / `clientKernelInfo` / `clientExecute`
//   taking the port as first argument — any impl gets the composed behavior
//   by delegating to them (see ADR 0024, same pattern as jupyter-server's
//   `serverOpenNotebookSession` / `serverHandle` / `serverConnect`).
// - The Rust `Arc<T>` forwarding impls have no TS analogue (shared handles
//   are plain references) — skipped.
// - The mpsc `outgoing_rx.try_recv()` drain of the channel bus becomes
//   `bus.outgoing.splice(0)` over the bus's array queue.

import { MSG, executeRequest, kernelInfoRequest } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import type { Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus, KernelModel, KernelSpec, PatchSessionRequest, SessionModel } from "@dyn-rt/jupyter-server";
import { ClientError } from "../../error.ts";

/**
 * The result of one `execute_request`: the shell reply plus the iopub
 * broadcasts (status/outputs) in order.
 */
export interface ExecuteOutcome {
  /** The shell/control reply (`execute_reply`). */
  reply: Message;
  /** The iopub broadcasts (busy … outputs … idle) in order. */
  outputs: Message[];
}

/**
 * PORT: the server access a client talks to. Mirrors the jupyter server
 * surface: REST-ish operations (sessions, contents, kernels) plus the
 * channel connection for wire messages.
 */
export interface ClientTransport {
  // -- sessions (POST/GET/DELETE /api/sessions) --
  createSession(req: CreateSessionRequest): SessionModel;
  getSession(id: string): SessionModel;
  listSessions(): SessionModel[];
  updateSession(id: string, patch: PatchSessionRequest): SessionModel;
  deleteSession(id: string): void;

  // -- contents (GET/PUT/POST/DELETE /api/contents/{path}) --
  getContents(path: string, content: boolean): ContentModel;
  saveContents(path: string, model: ContentModel): ContentModel;
  createUntitled(path: string, ext?: string, fileType?: string): ContentModel;
  renameContents(oldPath: string, newPath: string): ContentModel;
  deleteContents(path: string): void;
  createCheckpoint(path: string): Checkpoint;

  // -- kernels (GET/POST/DELETE /api/kernels, /api/kernelspecs) --
  listKernelSpecs(): KernelSpec[];
  startKernel(name: string): KernelModel;
  listKernels(): KernelModel[];
  interruptKernel(id: string): void;
  shutdownKernel(id: string): void;

  // -- channels (WS /api/kernels/{id}/channels) --
  connect(kernelId: string): KernelChannelBus;
  /** Sends one message into the kernel's request inbox (the client->kernel channel end). */
  send(kernelId: string, msg: Message): void;
  /**
   * Dispatches one message directly (no inbox), returning the shell/control
   * reply if any. Broadcasts flow to the channel listeners from `connect`.
   */
  dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Message | undefined;
  /** Dispatches all pending inbox messages, returning the last reply. */
  dispatchPending(kernelId: string, ctx: ExecutionContext): Message | undefined;
}

/**
 * PORT (composite, ADR 0024): what it means to BE a jupyter client — a
 * [`ClientTransport`] plus the client identity (session/username used to
 * sign outgoing envelopes). The high-level operations are the free functions
 * below; the transport port stays the only inner seam: any transport
 * becomes a full client via `implements Client` + the identity methods.
 */
export interface Client extends ClientTransport {
  /** This client's session id (envelope `header.session`). */
  session(): string;

  /** This client's username (envelope `header.username`). */
  username(): string;
}

/** The Rust default method `Client::ctx`: the execution context handed to dispatch calls for `sessionId`. */
export function clientCtx(_client: Client, sessionId: string): ExecutionContext {
  return { sessionId, notebookMetadata: undefined, cellMetadata: undefined };
}

/**
 * The Rust default method `Client::open_session` (`POST /api/sessions`):
 * open (or get) a session binding a notebook path to a kernel. The server
 * resolves the kernel from the notebook's kernelspec metadata when
 * `kernelName` is `undefined`.
 */
export function clientOpenSession(client: Client, path: string, kernelName?: string): SessionModel {
  return client.createSession({ path, kernelName, notebookMetadata: undefined });
}

/**
 * The Rust default method `Client::kernel_info`: kernel_info_request →
 * kernel_info_reply (direct dispatch, no channel).
 */
export function clientKernelInfo(client: Client, kernelId: string): Message {
  const req = kernelInfoRequest(client.session(), client.username());
  const reply = client.dispatch(kernelId, req, clientCtx(client, ""));
  if (reply === undefined) {
    throw ClientError.noReply(MSG.KERNEL_INFO_REPLY);
  }
  return reply;
}

/**
 * The Rust default method `Client::execute`: executes one cell over a fresh
 * channel connection — sends `execute_request`, dispatches the inbox, and
 * collects the iopub broadcasts (busy … outputs … idle) plus the
 * execute_reply.
 */
export function clientExecute(client: Client, kernelId: string, code: string, cellId: string, sessionId: string): ExecuteOutcome {
  const bus = client.connect(kernelId);
  const request = executeRequest(code, cellId, client.session(), client.username());
  client.send(kernelId, request);
  const reply = client.dispatchPending(kernelId, clientCtx(client, sessionId));
  if (reply === undefined) {
    throw ClientError.noReply(MSG.EXECUTE_REPLY);
  }
  // Rust `while let Ok(msg) = bus.outgoing_rx.try_recv()`: drain the bus's outgoing queue.
  const outputs = bus.outgoing.splice(0);
  return { reply, outputs };
}
