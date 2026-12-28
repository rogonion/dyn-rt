// Local client transport (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client/src/adapters/client/local.rs:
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
 * Client transport over a local (same-process) server. Generic over the
 * server port (`S extends Server`, defaulting to `DefaultJupyterServer`):
 * every operation is a role-port call on the server, so a custom server
 * implementation is driven exactly like the default one. ASYNC-FIRST
 * (ADR 0025): the port methods return Promises like any remote-capable
 * transport; locally they resolve immediately.
 */
export class LocalTransport<S extends Server = DefaultJupyterServer> implements ClientTransport {
  private readonly serverHandle: S;

  constructor(server: S) {
    this.serverHandle = server;
  }

  /** The server this transport drives. */
  server(): S {
    return this.serverHandle;
  }

  /** Rust `?` on the role-port call: `ServerError`/`JupyterProtocolError` become `ClientError`, anything else an Adapter error. */
  private async call<T>(run: () => Promise<T>): Promise<T> {
    try {
      return await run();
    } catch (err) {
      throw toClientError(err);
    }
  }

  // -- sessions (POST/GET/DELETE /api/sessions) --

  async createSession(req: CreateSessionRequest): Promise<SessionModel> {
    return this.call(() => this.serverHandle.createOrGet(req));
  }

  async getSession(id: string): Promise<SessionModel> {
    return this.call(() => this.serverHandle.getSession(id));
  }

  async listSessions(): Promise<SessionModel[]> {
    return this.call(() => this.serverHandle.list());
  }

  async updateSession(id: string, patch: PatchSessionRequest): Promise<SessionModel> {
    return this.call(() => this.serverHandle.update(id, patch));
  }

  async deleteSession(id: string): Promise<void> {
    await this.call(() => this.serverHandle.deleteSession(id));
  }

  // -- contents (GET/PUT/POST/DELETE /api/contents/{path}) --

  async getContents(path: string, content: boolean): Promise<ContentModel> {
    return this.call(() => this.serverHandle.get(path, content));
  }

  async saveContents(path: string, model: ContentModel): Promise<ContentModel> {
    return this.call(() => this.serverHandle.save(path, model));
  }

  async createUntitled(path: string, ext?: string, fileType?: string): Promise<ContentModel> {
    return this.call(() => this.serverHandle.createUntitled(path, ext, fileType));
  }

  async renameContents(oldPath: string, newPath: string): Promise<ContentModel> {
    return this.call(() => this.serverHandle.rename(oldPath, newPath));
  }

  async deleteContents(path: string): Promise<void> {
    await this.call(() => this.serverHandle.delete(path));
  }

  async createCheckpoint(path: string): Promise<Checkpoint> {
    return this.call(() => this.serverHandle.createCheckpoint(path));
  }

  // -- kernels (GET/POST/DELETE /api/kernels, /api/kernelspecs) --

  listKernelSpecs(): KernelSpec[] {
    return this.callSync(() => this.serverHandle.listSpecs());
  }

  async startKernel(name: string): Promise<KernelModel> {
    return this.call(() => this.serverHandle.startKernel(name, undefined));
  }

  async listKernels(): Promise<KernelModel[]> {
    return this.call(() => this.serverHandle.listKernels());
  }

  async interruptKernel(id: string): Promise<void> {
    await this.call(() => this.serverHandle.interruptKernel(id));
  }

  async shutdownKernel(id: string): Promise<void> {
    await this.call(() => this.serverHandle.shutdownKernel(id));
  }

  // -- channels (WS /api/kernels/{id}/channels) --

  async connect(kernelId: string): Promise<KernelChannelBus> {
    return this.call(() => this.serverHandle.connect(kernelId));
  }

  async send(kernelId: string, msg: Message): Promise<void> {
    await this.call(() => this.serverHandle.sendRequest(kernelId, msg));
  }

  async dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Promise<Message | undefined> {
    return this.call(async () => (await this.serverHandle.dispatch(kernelId, msg, ctx)).reply);
  }

  async dispatchPending(kernelId: string, ctx: ExecutionContext): Promise<Message | undefined> {
    return this.call(async () => {
      const pending = await this.serverHandle.pollInbox(kernelId);
      let lastReply: Message | undefined;
      for (const msg of pending) {
        lastReply = (await this.serverHandle.dispatch(kernelId, msg, ctx)).reply;
      }
      return lastReply;
    });
  }

  /** Sync path for the one pure-metadata accessor (`listKernelSpecs`). */
  private callSync<T>(run: () => T): T {
    try {
      return run();
    } catch (err) {
      throw toClientError(err);
    }
  }
}
