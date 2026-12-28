// Default in-process SessionManager (ADR 0019), port of
// libs/rust/runtime/jupyter-server/src/adapters/server/sessions.rs: binds a
// notebook path to a running kernel. Creating a session fetches the notebook
// via the contents service, extracts its metadata (kernelspec name wins), and
// starts the kernel through the kernel manager.
//
// TS adaptations: the `Mutex<HashMap>` pair collapses to plain `Map`s, and
// the generic `<C: ContentsService, K: KernelManager>` stays generic with the
// port interfaces as type-parameter defaults (Rust has no defaults here; the
// composed server supplies them).

import { newMsgId } from "@dyn-rt/jupyter-protocol";
import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import { asMap, scalarString } from "@dyn-rt/reflect";
import { ServerError } from "../../error.ts";
import type { CreateSessionRequest, PatchSessionRequest, SessionModel } from "../../domain/server/models.ts";
import type { ContentsService, KernelManager, SessionManager } from "../../domain/server/ports.ts";

/** Default kernel name used when the notebook metadata has no kernelspec. */
export const DEFAULT_KERNEL_NAME = "dynrt";

/** Session manager over any contents service + kernel manager. */
export class DefaultSessionManager<C extends ContentsService = ContentsService, K extends KernelManager = KernelManager> implements SessionManager {
  readonly contents: C;
  readonly kernels: K;
  private readonly sessions = new Map<string, SessionModel>();
  private readonly byPath = new Map<string, string>();

  constructor(contents: C, kernels: K) {
    this.contents = contents;
    this.kernels = kernels;
  }

  /**
   * The kernel name for a session request: explicit request arg, else the
   * notebook's kernelspec metadata, else the default.
   */
  private static resolveKernelName(req: CreateSessionRequest, notebookMetadata: EntityMap | undefined): string {
    if (req.kernelName !== undefined) {
      return req.kernelName;
    }
    if (notebookMetadata !== undefined) {
      const kernelspec = asMap(notebookMetadata["kernelspec"]);
      const name = kernelspec === undefined ? undefined : scalarString(kernelspec["name"]);
      if (name !== undefined) {
        return name;
      }
    }
    return DEFAULT_KERNEL_NAME;
  }

  async createOrGet(req: CreateSessionRequest) {
    const existingId = this.byPath.get(req.path);
    if (existingId !== undefined) {
      const existing = this.sessions.get(existingId);
      if (existing !== undefined) {
        return cloneSession(existing);
      }
    }
    // fetch the notebook and extract its metadata (protocol fidelity only;
    // the dyn-rt core never requires it — ADR 0018)
    const model = await this.contents.get(req.path, true);
    const notebookMetadata = "Notebook" in model.content ? model.content.Notebook.metadata() : undefined;
    const metadata = req.notebookMetadata ?? notebookMetadata;
    const kernelName = DefaultSessionManager.resolveKernelName(req, metadata);
    const kernel = await this.kernels.startKernel(kernelName, metadata);
    const segments = req.path.split("/");
    const name = segments[segments.length - 1] ?? req.path;
    const session: SessionModel = {
      id: newMsgId(),
      path: req.path,
      name,
      kernel,
    };
    this.byPath.set(req.path, session.id);
    this.sessions.set(session.id, cloneSession(session));
    return cloneSession(session);
  }

  async getSession(id: string) {
    const session = this.sessions.get(id);
    if (session === undefined) throw ServerError.notFound("session", id);
    return cloneSession(session);
  }

  async list() {
    return [...this.sessions.values()].map(cloneSession);
  }

  async update(id: string, patch: PatchSessionRequest) {
    const session = this.sessions.get(id);
    if (session === undefined) throw ServerError.notFound("session", id);
    if (patch.path !== undefined) {
      await this.byPath.delete(session.path);
      this.byPath.set(patch.path, id);
      session.path = patch.path;
    }
    if (patch.name !== undefined) {
      session.name = patch.name;
    }
    if (patch.kernelName !== undefined) {
      await this.kernels.shutdownKernel(session.kernel.id);
      session.kernel = await this.kernels.startKernel(patch.kernelName, undefined);
    }
    return cloneSession(session);
  }

  async deleteSession(id: string) {
    const session = this.sessions.get(id);
    if (session === undefined) throw ServerError.notFound("session", id);
    await this.sessions.delete(id);
    await this.byPath.delete(session.path);
    await this.kernels.shutdownKernel(session.kernel.id);
  }
}

/** Rust `Clone` on `SessionModel` (KernelModel is plain data). */
function cloneSession(session: SessionModel): SessionModel {
  return { id: session.id, path: session.path, name: session.name, kernel: { ...session.kernel } };
}
