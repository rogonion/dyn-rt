// In-process client transport (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client/src/adapters/client/inprocess.rs:
// drives any jupyter-server `Server` port directly — the
// `DefaultJupyterServer` by default, but any custom `implements Server`
// works too. A wire adapter (WS/REST/ZMQ) implements the same
// `ClientTransport` port later.
//
// TS adaptation: every operation is a role-port call on the server
// (`createOrGet` / `getSession` / `list` / `update` / `deleteSession` for
// sessions, `get` / `save` / `createUntitled` / `rename` / `delete` /
// `createCheckpoint` for contents, `listSpecs` / `startKernel` /
// `listKernels` / `interruptKernel` / `shutdownKernel` for kernels, and
// `connect` / `sendRequest` / `dispatch` / `pollInbox` for channels), so a
// custom server implementation is driven exactly like the default one. The
// Rust `?`-conversion of `ServerError` into `ClientError` becomes an
// explicit `toClientError` wrap in `call`.

import type { Message } from "@dyn-rt/jupyter-protocol";
import type {
  Checkpoint,
  ContentModel,
  CreateSessionRequest,
  DefaultJupyterServer,
  ExecutionContext,
  KernelChannelBus,
  KernelModel,
  KernelSpec,
  PatchSessionRequest,
  Server,
  SessionModel,
} from "@dyn-rt/jupyter-server";
import type { ClientTransport } from "../../domain/client/index.ts";
import { toClientError } from "../../error.ts";

/**
 * Client transport over an in-process server. Generic over the server port
 * (`S extends Server`, defaulting to `DefaultJupyterServer`): every
 * operation is a role-port call on the server, so a custom server
 * implementation is driven exactly like the default one.
 */
export class InProcessTransport<S extends Server = DefaultJupyterServer> implements ClientTransport {
  private readonly serverHandle: S;

  constructor(server: S) {
    this.serverHandle = server;
  }

  /** The server this transport drives. */
  server(): S {
    return this.serverHandle;
  }

  /** Rust `?` on the role-port call: `ServerError`/`JupyterProtocolError` become `ClientError`, anything else an Adapter error. */
  private call<T>(run: () => T): T {
    try {
      return run();
    } catch (err) {
      throw toClientError(err);
    }
  }

  // -- sessions (POST/GET/DELETE /api/sessions) --

  createSession(req: CreateSessionRequest): SessionModel {
    return this.call(() => this.serverHandle.createOrGet(req));
  }

  getSession(id: string): SessionModel {
    return this.call(() => this.serverHandle.getSession(id));
  }

  listSessions(): SessionModel[] {
    return this.call(() => this.serverHandle.list());
  }

  updateSession(id: string, patch: PatchSessionRequest): SessionModel {
    return this.call(() => this.serverHandle.update(id, patch));
  }

  deleteSession(id: string): void {
    this.call(() => this.serverHandle.deleteSession(id));
  }

  // -- contents (GET/PUT/POST/DELETE /api/contents/{path}) --

  getContents(path: string, content: boolean): ContentModel {
    return this.call(() => this.serverHandle.get(path, content));
  }

  saveContents(path: string, model: ContentModel): ContentModel {
    return this.call(() => this.serverHandle.save(path, model));
  }

  createUntitled(path: string, ext?: string, fileType?: string): ContentModel {
    return this.call(() => this.serverHandle.createUntitled(path, ext, fileType));
  }

  renameContents(oldPath: string, newPath: string): ContentModel {
    return this.call(() => this.serverHandle.rename(oldPath, newPath));
  }

  deleteContents(path: string): void {
    this.call(() => this.serverHandle.delete(path));
  }

  createCheckpoint(path: string): Checkpoint {
    return this.call(() => this.serverHandle.createCheckpoint(path));
  }

  // -- kernels (GET/POST/DELETE /api/kernels, /api/kernelspecs) --

  listKernelSpecs(): KernelSpec[] {
    return this.call(() => this.serverHandle.listSpecs());
  }

  startKernel(name: string): KernelModel {
    return this.call(() => this.serverHandle.startKernel(name, undefined));
  }

  listKernels(): KernelModel[] {
    return this.call(() => this.serverHandle.listKernels());
  }

  interruptKernel(id: string): void {
    this.call(() => this.serverHandle.interruptKernel(id));
  }

  shutdownKernel(id: string): void {
    this.call(() => this.serverHandle.shutdownKernel(id));
  }

  // -- channels (WS /api/kernels/{id}/channels) --

  connect(kernelId: string): KernelChannelBus {
    return this.call(() => this.serverHandle.connect(kernelId));
  }

  send(kernelId: string, msg: Message): void {
    this.call(() => this.serverHandle.sendRequest(kernelId, msg));
  }

  dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Message | undefined {
    return this.call(() => this.serverHandle.dispatch(kernelId, msg, ctx).reply);
  }

  dispatchPending(kernelId: string, ctx: ExecutionContext): Message | undefined {
    return this.call(() => {
      const pending = this.serverHandle.pollInbox(kernelId);
      let lastReply: Message | undefined;
      for (const msg of pending) {
        lastReply = this.serverHandle.dispatch(kernelId, msg, ctx).reply;
      }
      return lastReply;
    });
  }
}
