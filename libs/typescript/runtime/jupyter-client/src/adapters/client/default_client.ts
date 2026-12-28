// jupyter-client application, client subdomain (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client/src/adapters/client/default_client.rs:
// the high-level `DefaultJupyterClient` lives directly in this module. It
// implements the composite [`Client`] port (a [`ClientTransport`] + identity)
// by delegating; the high-level operations (`openSession` / `kernelInfo` /
// `execute`) are the port's default methods (the `clientXxx` free functions),
// kept here as thin async wrappers so existing call sites don't change.

import type { Message } from "@dyn-rt/jupyter-protocol";
import type { Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus, KernelModel, KernelSpec, PatchSessionRequest, SessionModel } from "@dyn-rt/jupyter-server";
import type { Client, ClientTransport, ExecuteOutcome } from "../../domain/client/index.ts";
import { clientExecute, clientKernelInfo, clientOpenSession } from "../../domain/client/index.ts";

/**
 * A general-purpose jupyter client over any [`ClientTransport`].
 *
 * It IS a transport (delegating to its inner one), so it gets the full
 * composite [`Client`] port for free. ASYNC-FIRST (ADR 0025): transport
 * methods return Promises like any remote-capable client.
 */
export class DefaultJupyterClient<T extends ClientTransport> implements Client {
  private readonly transportHandle: T;
  private readonly sessionId: string;
  private readonly usernameValue: string;

  constructor(transport: T, session: string, username: string) {
    this.transportHandle = transport;
    this.sessionId = session;
    this.usernameValue = username;
  }

  /** The inner transport this client delegates to. */
  transport(): T {
    return this.transportHandle;
  }

  // -- identity (the composite Client port) --

  session(): string {
    return this.sessionId;
  }

  username(): string {
    return this.usernameValue;
  }

  // -- sessions / contents / kernels (REST-ish surface) --

  async openSession(path: string, kernelName?: string): Promise<SessionModel> {
    return clientOpenSession(this, path, kernelName);
  }

  async getSession(id: string): Promise<SessionModel> {
    return this.transportHandle.getSession(id);
  }

  async updateSession(id: string, patch: PatchSessionRequest): Promise<SessionModel> {
    return this.transportHandle.updateSession(id, patch);
  }

  async listSessions(): Promise<SessionModel[]> {
    return this.transportHandle.listSessions();
  }

  async closeSession(id: string): Promise<void> {
    await this.transportHandle.deleteSession(id);
  }

  async getContents(path: string, content: boolean): Promise<ContentModel> {
    return this.transportHandle.getContents(path, content);
  }

  async saveContents(path: string, model: ContentModel): Promise<ContentModel> {
    return this.transportHandle.saveContents(path, model);
  }

  async createUntitled(path: string, ext?: string, fileType?: string): Promise<ContentModel> {
    return this.transportHandle.createUntitled(path, ext, fileType);
  }

  async checkpoint(path: string): Promise<Checkpoint> {
    return this.transportHandle.createCheckpoint(path);
  }

  kernelSpecs(): KernelSpec[] {
    return this.transportHandle.listKernelSpecs();
  }

  async listKernels(): Promise<KernelModel[]> {
    return this.transportHandle.listKernels();
  }

  async interrupt(kernelId: string): Promise<void> {
    await this.transportHandle.interruptKernel(kernelId);
  }

  async shutdown(kernelId: string): Promise<void> {
    await this.transportHandle.shutdownKernel(kernelId);
  }

  // -- wire messages --

  /** kernel_info_request → kernel_info_reply (direct dispatch, no channel). */
  async kernelInfo(kernelId: string): Promise<Message> {
    return clientKernelInfo(this, kernelId);
  }

  /**
   * Executes one cell over a fresh channel connection: sends
   * `execute_request`, dispatches the inbox, and collects the iopub
   * broadcasts (busy … outputs … idle) plus the execute_reply.
   */
  async execute(kernelId: string, code: string, cellId: string, sessionId: string): Promise<ExecuteOutcome> {
    return clientExecute(this, kernelId, code, cellId, sessionId);
  }

  // -- ClientTransport delegation: the client IS a transport over its inner one --

  async createSession(req: CreateSessionRequest): Promise<SessionModel> {
    return this.transportHandle.createSession(req);
  }

  async deleteSession(id: string): Promise<void> {
    await this.transportHandle.deleteSession(id);
  }

  async renameContents(oldPath: string, newPath: string): Promise<ContentModel> {
    return this.transportHandle.renameContents(oldPath, newPath);
  }

  async deleteContents(path: string): Promise<void> {
    await this.transportHandle.deleteContents(path);
  }

  async createCheckpoint(path: string): Promise<Checkpoint> {
    return this.transportHandle.createCheckpoint(path);
  }

  listKernelSpecs(): KernelSpec[] {
    return this.transportHandle.listKernelSpecs();
  }

  async startKernel(name: string): Promise<KernelModel> {
    return this.transportHandle.startKernel(name);
  }

  async interruptKernel(id: string): Promise<void> {
    await this.transportHandle.interruptKernel(id);
  }

  async shutdownKernel(id: string): Promise<void> {
    await this.transportHandle.shutdownKernel(id);
  }

  async connect(kernelId: string): Promise<KernelChannelBus> {
    return this.transportHandle.connect(kernelId);
  }

  async send(kernelId: string, msg: Message): Promise<void> {
    await this.transportHandle.send(kernelId, msg);
  }

  async dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Promise<Message | undefined> {
    return this.transportHandle.dispatch(kernelId, msg, ctx);
  }

  async dispatchPending(kernelId: string, ctx: ExecutionContext): Promise<Message | undefined> {
    return this.transportHandle.dispatchPending(kernelId, ctx);
  }
}
