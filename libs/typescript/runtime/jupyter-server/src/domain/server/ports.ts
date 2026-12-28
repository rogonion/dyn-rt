// jupyter-server domain, server side: the five port roles (ADR 0019), port of
// libs/rust/runtime/jupyter-server/src/domain/server/ports.rs — modeled on
// the jupyter server REST/WS surface but SYNC and std-only — a ZMQ/WS adapter
// wraps them later without touching the domain (ADR 0002).
//
// TS adaptations:
// - Rust traits -> interfaces; `Result<T, ServerError>` -> return `T`, throw
//   `ServerError` (so no error type appears in the signatures).
// - Rust `Option<T>` parameters at boundaries -> `T | undefined` (optional
//   parameters / `| undefined` fields).
// - Rust default trait methods (KernelManager::kernel_id_for_name /
//   dispatch_by_name, Server::open_notebook_session / handle / connect)
//   become free functions taking the port as first argument — any impl gets
//   the composed behavior by delegating to them (see ADR 0024).
// - The mpsc channel pair of `KernelChannelBus` becomes two array queues (see
//   the class below).
// - Method-name disambiguation: Rust qualifies `ContentsService::get` vs
//   `SessionManager::get` at the call site; a TS composite interface cannot
//   carry two different `get`s, so the session side is `getSession` /
//   `deleteSession` (the contents side keeps `get` / `delete`).

import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import type { Checkpoint, ContentModel, CreateSessionRequest, KernelInfo, KernelModel, KernelSpec, PatchSessionRequest, SessionModel } from "./models.ts";

/**
 * Per-session execution context handed to kernels: the session id plus the
 * notebook/cell metadata extracted by the session manager. The dyn-rt core
 * never requires the metadata — the code string is the carrier (ADR 0018) —
 * but the fields exist for protocol fidelity. (Rust `ExecutionContext` with
 * `Default`: `defaultExecutionContext()`.)
 */
export interface ExecutionContext {
  sessionId: string;
  notebookMetadata?: EntityMap;
  cellMetadata?: EntityMap;
}

/** Rust `ExecutionContext::default()`: empty session id, no metadata. */
export function defaultExecutionContext(): ExecutionContext {
  return { sessionId: "" };
}

/**
 * What a kernel produces for one request: an optional shell/control reply
 * plus the iopub broadcasts (status/outputs), in order. (Rust `KernelReply`
 * with `Default`: `defaultKernelReply()`.)
 */
export interface KernelReply {
  reply: Message | undefined;
  broadcasts: Message[];
}

/** Rust `KernelReply::default()`: no reply, no broadcasts. */
export function defaultKernelReply(): KernelReply {
  return { reply: undefined, broadcasts: [] };
}

/**
 * The two ends of a client↔kernel channel connection. In-process Rust uses a
 * std mpsc pair (`incoming_tx` / `outgoing_rx`); TS replaces it with two array
 * queues: `incoming` is the kernel's SHARED inbox array (every connected
 * bus holds the same reference, so `send` lands in the kernel's inbox and
 * `KernelManager.pollInbox` drains it), and `outgoing` is this connection's
 * own broadcast queue (the manager pushes broadcasts to every connected
 * bus's `outgoing`). `close()` models the Rust receiver being dropped: later
 * deliveries fail and the manager prunes the listener.
 */
export class KernelChannelBus {
  /** Client sends requests here (shared with the kernel's inbox). */
  readonly incoming: Message[];
  /** Client receives the kernel's broadcasts (iopub + shell replies) here. */
  readonly outgoing: Message[] = [];
  private busClosed = false;

  constructor(incoming: Message[]) {
    this.incoming = incoming;
  }

  /** Client sends one request into the kernel's inbox (Rust `incoming_tx.send`). */
  send(message: Message): void {
    this.incoming.push(message);
  }

  /**
   * Delivers one broadcast to this connection (Rust listener `tx.send`).
   * Returns false once the client end is closed, so the manager can prune it.
   */
  deliver(message: Message): boolean {
    if (this.busClosed) return false;
    this.outgoing.push(message);
    return true;
  }

  /** The client end is gone (Rust `drop(bus)`); later deliveries fail. */
  close(): void {
    this.busClosed = true;
  }

  /** Whether the client end has been closed. */
  get closed(): boolean {
    return this.busClosed;
  }
}

/**
 * PORT: a running kernel's execution engine. One impl per language strategy
 * (the md-router-kernel for dyn-rt markdown, a ZMQ bridge for python, a remote
 * proxy, …). ASYNC-FIRST (ADR 0025): work methods return Promises so a local
 * or remote backend shares one contract; `info()` stays sync.
 * Rust `Box<dyn KernelBackend>` collapses to the interface itself.
 */
export interface KernelBackend {
  /** Static metadata for `kernel_info_request`. */
  info(): KernelInfo;

  /**
   * Handles one shell/control request. The implementation emits outputs via
   * the returned broadcasts; the server wraps execution in busy/idle status.
   */
  handle(request: Message, ctx: ExecutionContext): Promise<KernelReply>;

  /** Interrupt a running execution without tearing down kernel state. */
  interrupt(): Promise<void>;

  /** Shut down; `restart=true` re-initializes fresh state under the same id. */
  shutdown(restart: boolean): Promise<void>;
}

/**
 * PORT: discovers and instantiates kernels (backs `/api/kernelspecs` and
 * `POST /api/kernels`).
 */
export interface KernelProvisioner {
  /** Lists the available kernel specs. */
  listSpecs(): KernelSpec[];

  /** Launches a kernel of the given spec name, booting with the notebook's metadata when given. */
  launch(kernelName: string, notebookMetadata?: EntityMap): Promise<KernelBackend>;
}

/**
 * PORT: the contents service — the dumb store of notebook/file content
 * (`/api/contents/*`). It never interprets cells.
 */
export interface ContentsService {
  get(path: string, content: boolean): Promise<ContentModel>;
  save(path: string, model: ContentModel): Promise<ContentModel>;
  createUntitled(path: string, ext?: string, fileType?: string): Promise<ContentModel>;
  rename(oldPath: string, newPath: string): Promise<ContentModel>;
  delete(path: string): Promise<void>;
  createCheckpoint(path: string): Promise<Checkpoint>;
  restoreCheckpoint(path: string, checkpointId: string): Promise<void>;
}

/**
 * PORT: the session manager (`/api/sessions`): binds a notebook path to a
 * running kernel. Creating a session fetches the notebook via the contents
 * service, extracts its metadata, and starts the kernel via the kernel manager.
 */
export interface SessionManager {
  createOrGet(req: CreateSessionRequest): Promise<SessionModel>;
  getSession(id: string): Promise<SessionModel>;
  list(): Promise<SessionModel[]>;
  update(id: string, patch: PatchSessionRequest): Promise<SessionModel>;
  deleteSession(id: string): Promise<void>;
}

/**
 * PORT: the kernel manager (`/api/kernels` + WS `/api/kernels/{id}/channels`).
 */
export interface KernelManager {
  startKernel(name: string, notebookMetadata?: EntityMap): Promise<KernelModel>;
  getKernel(id: string): Promise<KernelModel>;
  listKernels(): Promise<KernelModel[]>;
  interruptKernel(id: string): Promise<void>;
  restartKernel(id: string): Promise<void>;
  shutdownKernel(id: string): Promise<void>;
  /** Pairs a client→kernel request sender with the kernel's broadcast stream. */
  connectChannels(id: string): Promise<KernelChannelBus>;

  /**
   * Handles one client message for a kernel: dispatches to the backend with
   * busy/idle wrapping, broadcasts iopub messages to channel listeners, and
   * returns the shell/control reply.
   */
  dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Promise<KernelReply>;

  /** The provisioner this manager launches kernels from (backs `/api/kernelspecs`). */
  provisioner(): KernelProvisioner;

  /** Sends one client request into the kernel's inbox (the client→kernel channel end, shared by all connections). */
  sendRequest(kernelId: string, msg: Message): Promise<void>;

  /** Drains pending client requests from a kernel's inbox (the in-process server loop: read requests here, dispatch each, deliver replies). */
  pollInbox(kernelId: string): Promise<Message[]>;

  /**
   * Start-or-get: the id of the running kernel of spec `name`, launching it
   * first when needed. A kernel of that name currently checked out (mid-
   * dispatch) is not listed, so a re-entrant proxy hop starts a fresh
   * instance — the stamp chain is the loop guard.
   */
  kernelIdForName(name: string): Promise<string>;

  /**
   * Routes one client message to the kernel of spec `name` (starting it if
   * needed) — the server-side half of middleware-kernel proxying: the
   * downstream kernel is a normal server kernel, dispatched exactly like a
   * session-bound one.
   */
  dispatchByName(name: string, request: Message, ctx: ExecutionContext): Promise<KernelReply>;
}

/**
 * The Rust default method `KernelManager::kernel_id_for_name` as a free
 * function over any `KernelManager`.
 */
export async function kernelIdForName(manager: KernelManager, name: string): Promise<string> {
  const running = (await manager.listKernels()).find((k) => k.name === name);
  if (running !== undefined) {
    return running.id;
  }
  return (await manager.startKernel(name, undefined)).id;
}

/**
 * The Rust default method `KernelManager::dispatch_by_name` as a free
 * function over any `KernelManager`.
 */
export async function dispatchByName(manager: KernelManager, name: string, request: Message, ctx: ExecutionContext): Promise<KernelReply> {
  const id = await kernelIdForName(manager, name);
  return manager.dispatch(id, request, ctx);
}

/**
 * PORT (composite, ADR 0024): what it means to BE a jupyter server — all five
 * role ports at once, plus the composed cross-role operations. The role ports
 * above remain separate (each is implementable and testable alone); this
 * interface only bundles them, so any server (the in-process one today, a
 * ZMQ/WS adapter later) is one `implements Server` away from being a full
 * server. The composed operations' default bodies are the free functions
 * `serverOpenNotebookSession` / `serverHandle` / `serverConnect` below.
 */
export interface Server extends KernelProvisioner, KernelManager, SessionManager, ContentsService {
  /** Composed REST flow (`POST /api/sessions`): pulls the notebook from contents for its metadata, then creates-or-gets the session. */
  openNotebookSession(path: string, kernelName?: string): Promise<SessionModel>;

  /** Composed WS flow: handle one client message for a kernel (dispatch + busy/idle wrapping + broadcasts + reply). */
  handle(kernelId: string, msg: Message, ctx: ExecutionContext): Promise<KernelReply>;

  /** Composed: connect a client channel to a kernel (WS `/api/kernels/{id}/channels`). */
  connect(kernelId: string): Promise<KernelChannelBus>;
}

/** The Rust default method `Server::open_notebook_session` over any `Server`. */
export async function serverOpenNotebookSession(server: Server, path: string, kernelName?: string): Promise<SessionModel> {
  const model = await server.get(path, true);
  const notebookMetadata = "Notebook" in model.content ? model.content.Notebook.metadata() : undefined;
  return server.createOrGet({ path, kernelName, notebookMetadata });
}

/** The Rust default method `Server::handle` over any `Server`. */
export async function serverHandle(server: Server, kernelId: string, msg: Message, ctx: ExecutionContext): Promise<KernelReply> {
  return server.dispatch(kernelId, msg, ctx);
}

/** The Rust default method `Server::connect` over any `Server`. */
export async function serverConnect(server: Server, kernelId: string): Promise<KernelChannelBus> {
  return server.connectChannels(kernelId);
}
