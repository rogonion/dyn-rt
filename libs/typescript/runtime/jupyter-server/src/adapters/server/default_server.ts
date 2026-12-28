// The composed in-process jupyter server (ADR 0019/0024), port of
// libs/rust/runtime/jupyter-server/src/adapters/server/default_server.rs:
// contents store, kernel manager, and session manager wired together,
// std-only. A ZMQ/WS adapter later exposes the same operations over the
// wire without touching the domain.
//
// TS adaptations: single-threaded by design, so the Rust `Arc<Mutex<..>>`
// sharing and the `Clone` bounds collapse to plain reference sharing; the
// struct stays generic over the contents service `C` and kernel manager `K`
// (ADR 0024), with the default type parameters keeping `DefaultJupyterServer`
// meaning the all-default composition while `withParts` swaps any sub-port.

import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import type {
  Checkpoint,
  ContentModel,
  CreateSessionRequest,
  ExecutionContext,
  KernelBackend,
  KernelChannelBus,
  KernelManager,
  KernelModel,
  KernelProvisioner,
  KernelReply,
  KernelSpec,
  PatchSessionRequest,
  Server,
  SessionModel,
} from "../../domain/server/index.ts";
import { type ContentsService, serverConnect, serverHandle, serverOpenNotebookSession } from "../../domain/server/index.ts";
import { InMemoryContentsService } from "./contents.ts";
import { DefaultKernelManager } from "./kernel_manager.ts";
import { DefaultSessionManager } from "./sessions.ts";

/**
 * The composed default server. Create with a provisioner (which knows the
 * available kernels — e.g. one that launches the md-uri-router-kernel for
 * `dynrt`), or with `withParts` to also override the contents service and/or
 * kernel manager.
 */
export class DefaultJupyterServer<C extends ContentsService = InMemoryContentsService, K extends KernelManager = DefaultKernelManager> implements Server {
  readonly contents: C;
  readonly kernels: K;
  readonly sessions: DefaultSessionManager<C, K>;

  private constructor(contents: C, kernels: K) {
    this.contents = contents;
    this.kernels = kernels;
    this.sessions = new DefaultSessionManager(contents, kernels);
  }

  /** The all-default composition over a fresh in-memory contents store and a kernel manager on `provisioner`. */
  static new(provisioner: KernelProvisioner): DefaultJupyterServer<InMemoryContentsService, DefaultKernelManager> {
    return DefaultJupyterServer.withParts(new InMemoryContentsService(), new DefaultKernelManager(provisioner));
  }

  /** Compose the server from its sub-ports: the session manager is wired over the given contents service and kernel manager. */
  static withParts<C extends ContentsService, K extends KernelManager>(contents: C, kernels: K): DefaultJupyterServer<C, K> {
    return new DefaultJupyterServer(contents, kernels);
  }

  /**
   * Handles one client message for a kernel: dispatches to the backend with
   * busy/idle wrapping, broadcasts iopub messages to channel listeners, and
   * returns the shell/control reply.
   */
  async handleMessage(kernelId: string, msg: Message, ctx: ExecutionContext) {
    return await this.handle(kernelId, msg, ctx);
  }

  /** Composed: connect a client channel to a kernel (WS /api/kernels/{id}/channels). */
  async connect(kernelId: string) {
    return await serverConnect(this, kernelId);
  }

  /** Composed REST flow (`POST /api/sessions`) over this server. */
  async openNotebookSession(path: string, kernelName?: string) {
    return await serverOpenNotebookSession(this, path, kernelName);
  }

  /** Composed WS flow: handle one client message for a kernel. */
  async handle(kernelId: string, msg: Message, ctx: ExecutionContext) {
    return await serverHandle(this, kernelId, msg, ctx);
  }

  // The five role ports, delegated to the composed parts — so
  // `DefaultJupyterServer` is a full `Server` (ADR 0024 composite port),
  // whatever `C`/`K` are.

  // KernelProvisioner
  listSpecs(): KernelSpec[] {
    return this.kernels.provisioner().listSpecs();
  }

  async launch(kernelName: string, notebookMetadata?: EntityMap) {
    return this.kernels.provisioner().launch(kernelName, notebookMetadata);
  }

  // KernelManager
  async startKernel(name: string, notebookMetadata?: EntityMap) {
    return await this.kernels.startKernel(name, notebookMetadata);
  }

  async getKernel(id: string) {
    return await this.kernels.getKernel(id);
  }

  async listKernels() {
    return await this.kernels.listKernels();
  }

  async interruptKernel(id: string) {
    await this.kernels.interruptKernel(id);
  }

  async restartKernel(id: string) {
    await this.kernels.restartKernel(id);
  }

  async shutdownKernel(id: string) {
    await this.kernels.shutdownKernel(id);
  }

  async connectChannels(id: string) {
    return await this.kernels.connectChannels(id);
  }

  async dispatch(kernelId: string, msg: Message, ctx: ExecutionContext) {
    return await this.kernels.dispatch(kernelId, msg, ctx);
  }

  provisioner(): KernelProvisioner {
    return this.kernels.provisioner();
  }

  async sendRequest(kernelId: string, msg: Message) {
    await this.kernels.sendRequest(kernelId, msg);
  }

  async pollInbox(kernelId: string) {
    return await this.kernels.pollInbox(kernelId);
  }

  async kernelIdForName(name: string) {
    return await this.kernels.kernelIdForName(name);
  }

  async dispatchByName(name: string, request: Message, ctx: ExecutionContext) {
    return await this.kernels.dispatchByName(name, request, ctx);
  }

  // SessionManager
  async createOrGet(req: CreateSessionRequest) {
    return await this.sessions.createOrGet(req);
  }

  async getSession(id: string) {
    return await this.sessions.getSession(id);
  }

  async list() {
    return this.sessions.list();
  }

  async update(id: string, patch: PatchSessionRequest) {
    return await this.sessions.update(id, patch);
  }

  async deleteSession(id: string) {
    await this.sessions.deleteSession(id);
  }

  // ContentsService
  async get(path: string, content: boolean) {
    return this.contents.get(path, content);
  }

  async save(path: string, model: ContentModel) {
    return await this.contents.save(path, model);
  }

  async createUntitled(path: string, ext?: string, fileType?: string) {
    return await this.contents.createUntitled(path, ext, fileType);
  }

  async rename(oldPath: string, newPath: string) {
    return await this.contents.rename(oldPath, newPath);
  }

  async delete(path: string) {
    await this.contents.delete(path);
  }

  async createCheckpoint(path: string) {
    return await this.contents.createCheckpoint(path);
  }

  async restoreCheckpoint(path: string, checkpointId: string) {
    await this.contents.restoreCheckpoint(path, checkpointId);
  }
}
