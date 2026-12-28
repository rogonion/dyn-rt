// jupyter-client application, client subdomain (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-client/src/adapters/client/default_client.rs:
// the high-level `DefaultJupyterClient` lives directly in this module. It
// implements the composite [`Client`] port (a [`ClientTransport`] + identity)
// by delegating; the high-level operations (`openSession` / `kernelInfo` /
// `execute`) are the port's default methods (the `clientXxx` free functions),
// kept here as thin wrappers so existing call sites don't change.

import type { Message } from "@dyn-rt/jupyter-protocol";
import type { Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus, KernelModel, KernelSpec, PatchSessionRequest, SessionModel } from "@dyn-rt/jupyter-server";
import type { Client, ClientTransport, ExecuteOutcome } from "../../domain/client/index.ts";
import { clientExecute, clientKernelInfo, clientOpenSession } from "../../domain/client/index.ts";

/**
 * A general-purpose jupyter client over any [`ClientTransport`].
 *
 * It IS a transport (delegating to its inner one), so it gets the full
 * composite [`Client`] port for free.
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

  openSession(path: string, kernelName?: string): SessionModel {
    return clientOpenSession(this, path, kernelName);
  }

  getSession(id: string): SessionModel {
    return this.transportHandle.getSession(id);
  }

  updateSession(id: string, patch: PatchSessionRequest): SessionModel {
    return this.transportHandle.updateSession(id, patch);
  }

  listSessions(): SessionModel[] {
    return this.transportHandle.listSessions();
  }

  closeSession(id: string): void {
    this.transportHandle.deleteSession(id);
  }

  getContents(path: string, content: boolean): ContentModel {
    return this.transportHandle.getContents(path, content);
  }

  saveContents(path: string, model: ContentModel): ContentModel {
    return this.transportHandle.saveContents(path, model);
  }

  createUntitled(path: string, ext?: string, fileType?: string): ContentModel {
    return this.transportHandle.createUntitled(path, ext, fileType);
  }

  checkpoint(path: string): Checkpoint {
    return this.transportHandle.createCheckpoint(path);
  }

  kernelSpecs(): KernelSpec[] {
    return this.transportHandle.listKernelSpecs();
  }

  listKernels(): KernelModel[] {
    return this.transportHandle.listKernels();
  }

  interrupt(kernelId: string): void {
    this.transportHandle.interruptKernel(kernelId);
  }

  shutdown(kernelId: string): void {
    this.transportHandle.shutdownKernel(kernelId);
  }

  // -- wire messages --

  /** kernel_info_request → kernel_info_reply (direct dispatch, no channel). */
  kernelInfo(kernelId: string): Message {
    return clientKernelInfo(this, kernelId);
  }

  /**
   * Executes one cell over a fresh channel connection: sends
   * `execute_request`, dispatches the inbox, and collects the iopub
   * broadcasts (busy … outputs … idle) plus the execute_reply.
   */
  execute(kernelId: string, code: string, cellId: string, sessionId: string): ExecuteOutcome {
    return clientExecute(this, kernelId, code, cellId, sessionId);
  }

  // -- ClientTransport delegation: the client IS a transport over its inner one --

  createSession(req: CreateSessionRequest): SessionModel {
    return this.transportHandle.createSession(req);
  }

  deleteSession(id: string): void {
    this.transportHandle.deleteSession(id);
  }

  renameContents(oldPath: string, newPath: string): ContentModel {
    return this.transportHandle.renameContents(oldPath, newPath);
  }

  deleteContents(path: string): void {
    this.transportHandle.deleteContents(path);
  }

  createCheckpoint(path: string): Checkpoint {
    return this.transportHandle.createCheckpoint(path);
  }

  listKernelSpecs(): KernelSpec[] {
    return this.transportHandle.listKernelSpecs();
  }

  startKernel(name: string): KernelModel {
    return this.transportHandle.startKernel(name);
  }

  interruptKernel(id: string): void {
    this.transportHandle.interruptKernel(id);
  }

  shutdownKernel(id: string): void {
    this.transportHandle.shutdownKernel(id);
  }

  connect(kernelId: string): KernelChannelBus {
    return this.transportHandle.connect(kernelId);
  }

  send(kernelId: string, msg: Message): void {
    this.transportHandle.send(kernelId, msg);
  }

  dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): Message | undefined {
    return this.transportHandle.dispatch(kernelId, msg, ctx);
  }

  dispatchPending(kernelId: string, ctx: ExecutionContext): Message | undefined {
    return this.transportHandle.dispatchPending(kernelId, ctx);
  }
}
