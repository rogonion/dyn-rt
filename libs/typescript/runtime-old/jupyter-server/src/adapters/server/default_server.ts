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
  handleMessage(kernelId: string, msg: Message, ctx: ExecutionContext): KernelReply {
    return this.handle(kernelId, msg, ctx);
  }

  /** Composed: connect a client channel to a kernel (WS /api/kernels/{id}/channels). */
  connect(kernelId: string): KernelChannelBus {
    return serverConnect(this, kernelId);
  }

  /** Composed REST flow (`POST /api/sessions`) over this server. */
  openNotebookSession(path: string, kernelName?: string): SessionModel {
    return serverOpenNotebookSession(this, path, kernelName);
  }

  /** Composed WS flow: handle one client message for a kernel. */
  handle(kernelId: string, msg: Message, ctx: ExecutionContext): KernelReply {
    return serverHandle(this, kernelId, msg, ctx);
  }

  // The five role ports, delegated to the composed parts — so
  // `DefaultJupyterServer` is a full `Server` (ADR 0024 composite port),
  // whatever `C`/`K` are.

  // KernelProvisioner
  listSpecs(): KernelSpec[] {
    return this.kernels.provisioner().listSpecs();
  }

  launch(kernelName: string, notebookMetadata?: EntityMap): KernelBackend {
    return this.kernels.provisioner().launch(kernelName, notebookMetadata);
  }

  // KernelManager
  startKernel(name: string, notebookMetadata?: EntityMap): KernelModel {
    return this.kernels.startKernel(name, notebookMetadata);
  }

  getKernel(id: string): KernelModel {
    return this.kernels.getKernel(id);
  }

  listKernels(): KernelModel[] {
    return this.kernels.listKernels();
  }

  interruptKernel(id: string): void {
    this.kernels.interruptKernel(id);
  }

  restartKernel(id: string): void {
    this.kernels.restartKernel(id);
  }

  shutdownKernel(id: string): void {
    this.kernels.shutdownKernel(id);
  }

  connectChannels(id: string): KernelChannelBus {
    return this.kernels.connectChannels(id);
  }

  dispatch(kernelId: string, msg: Message, ctx: ExecutionContext): KernelReply {
    return this.kernels.dispatch(kernelId, msg, ctx);
  }

  provisioner(): KernelProvisioner {
    return this.kernels.provisioner();
  }

  sendRequest(kernelId: string, msg: Message): void {
    this.kernels.sendRequest(kernelId, msg);
  }

  pollInbox(kernelId: string): Message[] {
    return this.kernels.pollInbox(kernelId);
  }

  kernelIdForName(name: string): string {
    return this.kernels.kernelIdForName(name);
  }

  dispatchByName(name: string, request: Message, ctx: ExecutionContext): KernelReply {
    return this.kernels.dispatchByName(name, request, ctx);
  }

  // SessionManager
  createOrGet(req: CreateSessionRequest): SessionModel {
    return this.sessions.createOrGet(req);
  }

  getSession(id: string): SessionModel {
    return this.sessions.getSession(id);
  }

  list(): SessionModel[] {
    return this.sessions.list();
  }

  update(id: string, patch: PatchSessionRequest): SessionModel {
    return this.sessions.update(id, patch);
  }

  deleteSession(id: string): void {
    this.sessions.deleteSession(id);
  }

  // ContentsService
  get(path: string, content: boolean): ContentModel {
    return this.contents.get(path, content);
  }

  save(path: string, model: ContentModel): ContentModel {
    return this.contents.save(path, model);
  }

  createUntitled(path: string, ext?: string, fileType?: string): ContentModel {
    return this.contents.createUntitled(path, ext, fileType);
  }

  rename(oldPath: string, newPath: string): ContentModel {
    return this.contents.rename(oldPath, newPath);
  }

  delete(path: string): void {
    this.contents.delete(path);
  }

  createCheckpoint(path: string): Checkpoint {
    return this.contents.createCheckpoint(path);
  }

  restoreCheckpoint(path: string, checkpointId: string): void {
    this.contents.restoreCheckpoint(path, checkpointId);
  }
}
