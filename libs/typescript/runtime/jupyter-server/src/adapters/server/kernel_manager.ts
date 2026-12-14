// Default in-process KernelManager (ADR 0019), port of
// libs/rust/runtime/jupyter-server/src/adapters/server/kernel_manager.rs: a
// registry of running kernels backed by a provisioner, with per-kernel
// channel listeners (the outgoing broadcast side of `KernelChannelBus`).
//
// TS adaptations: `Arc<Mutex<HashMap>>` collapses to a plain `Map`
// (single-threaded), the mpsc inbox becomes a shared `Message[]` array
// (drained by `pollInbox`), and the listener senders become the connected
// `KernelChannelBus`es (`deliver` returns false once a bus is closed, which
// is what made Rust's `listeners.retain(|tx| tx.send(..).is_ok())` prune).

import { MSG, newMsgId, systemDateIso8601 } from "@dyn-rt/jupyter-protocol";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { ServerError } from "../../error.ts";
import type { KernelModel, KernelSpec } from "../../domain/server/models.ts";
import type { ExecutionContext, KernelBackend, KernelManager, KernelProvisioner, KernelReply } from "../../domain/server/ports.ts";
import { KernelChannelBus, dispatchByName as dispatchByNameDefault, kernelIdForName as kernelIdForNameDefault } from "../../domain/server/ports.ts";
import { kernelInfoReply, statusMessage } from "./dispatch.ts";

/**
 * A running kernel: model + backend + the channel ends (requests inbox and
 * broadcast listeners).
 */
interface ActiveKernel {
  model: KernelModel;
  backend: KernelBackend;
  /** Client->kernel request queue: the server drains `inbox`, clients hold connected buses onto it. */
  inbox: Message[];
  /** Broadcast listeners (kernel->client channel ends). */
  buses: KernelChannelBus[];
}

/**
 * Registry of running kernels + the provisioner used to launch them. Sharing
 * an instance shares the registry, so the composed server and its session
 * manager manage the same kernels.
 */
export class DefaultKernelManager implements KernelManager {
  private readonly provisionerHandle: KernelProvisioner;
  private readonly kernels = new Map<string, ActiveKernel>();
  /** spec name -> kernel id, for start-or-get dispatch by name (mirrors the Rust registry's by-name index). */
  private readonly byName = new Map<string, string>();

  constructor(provisioner: KernelProvisioner) {
    this.provisionerHandle = provisioner;
  }

  /** Broadcasts a message to all channel listeners of a kernel. */
  broadcast(kernelId: string, msg: Message): void {
    const active = this.kernels.get(kernelId);
    if (active === undefined) return;
    active.buses = active.buses.filter((bus) => bus.deliver(msg));
    active.model.connections = active.buses.length;
  }

  /** Fans one broadcast out to the kernel's listeners, pruning closed ones (Rust `listeners.retain`). */
  private static fanOut(active: ActiveKernel, msg: Message): void {
    active.buses = active.buses.filter((bus) => bus.deliver(msg));
  }

  /** The dispatch body over a checked-out kernel (registry NOT holding it). */
  private dispatchActive(active: ActiveKernel, request: Message, ctx: ExecutionContext): KernelReply {
    active.model.lastActivity = systemDateIso8601();
    // kernel_info_request is answered by the server from the backend's
    // static info, without invoking the backend (protocol convention)
    if (request.envelope.header.msgType === MSG.KERNEL_INFO_REQUEST) {
      const reply = kernelInfoReply(request, active.backend.info());
      return { reply, broadcasts: [] };
    }
    const isExecute = request.envelope.header.msgType === MSG.EXECUTE_REQUEST;
    if (isExecute) {
      active.model.executionState = "busy";
      DefaultKernelManager.fanOut(active, statusMessage(request, "busy"));
    }
    const reply = active.backend.handle(request, ctx);
    // deliver the backend's broadcasts to listeners, in order
    for (const msg of reply.broadcasts) {
      DefaultKernelManager.fanOut(active, msg);
    }
    if (isExecute) {
      DefaultKernelManager.fanOut(active, statusMessage(request, "idle"));
      active.model.executionState = "idle";
    }
    return reply;
  }

  startKernel(name: string, notebookMetadata?: EntityMap): KernelModel {
    const backend = this.provisionerHandle.launch(name, notebookMetadata);
    const model: KernelModel = {
      id: newMsgId(),
      name,
      lastActivity: systemDateIso8601(),
      executionState: "idle",
      connections: 0,
    };
    this.kernels.set(model.id, { model: { ...model }, backend, inbox: [], buses: [] });
    this.byName.set(name, model.id);
    return model;
  }

  getKernel(id: string): KernelModel {
    return { ...this.activeOrThrow(id).model };
  }

  listKernels(): KernelModel[] {
    return [...this.kernels.values()].map((active) => ({ ...active.model }));
  }

  /** The kernelspecs the provisioner offers. */
  listSpecs(): KernelSpec[] {
    return this.provisionerHandle.listSpecs();
  }

  interruptKernel(id: string): void {
    this.activeOrThrow(id).backend.interrupt();
  }

  restartKernel(id: string): void {
    const active = this.activeOrThrow(id);
    const name = active.model.name;
    active.backend.shutdown(true);
    // re-launch a fresh backend under the same id
    active.backend = this.provisionerHandle.launch(name, undefined);
    active.model.executionState = "idle";
    active.model.lastActivity = systemDateIso8601();
  }

  shutdownKernel(id: string): void {
    const active = this.kernels.get(id);
    if (active === undefined) throw ServerError.notFound("kernel", id);
    this.kernels.delete(id);
    this.byName.delete(active.model.name);
    active.backend.shutdown(false);
  }

  connectChannels(id: string): KernelChannelBus {
    const active = this.activeOrThrow(id);
    const bus = new KernelChannelBus(active.inbox);
    active.buses.push(bus);
    active.model.connections = active.buses.length;
    return bus;
  }

  /**
   * Dispatches one client message to the kernel: wraps execution requests in
   * busy/idle status broadcasts, invokes the backend, forwards the reply.
   * The kernel is taken OUT of the registry while its backend runs, so a
   * backend that re-enters the manager (e.g. a middleware kernel proxying to
   * another kernel) sees it unlisted instead of deadlocking on the registry
   * lock.
   */
  dispatch(kernelId: string, request: Message, ctx: ExecutionContext): KernelReply {
    const active = this.kernels.get(kernelId);
    if (active === undefined) throw ServerError.notFound("kernel", kernelId);
    this.kernels.delete(kernelId);
    try {
      return this.dispatchActive(active, request, ctx);
    } finally {
      this.kernels.set(kernelId, active);
    }
  }

  provisioner(): KernelProvisioner {
    return this.provisionerHandle;
  }

  sendRequest(kernelId: string, msg: Message): void {
    this.activeOrThrow(kernelId).inbox.push(msg);
  }

  pollInbox(kernelId: string): Message[] {
    return this.activeOrThrow(kernelId).inbox.splice(0);
  }

  kernelIdForName(name: string): string {
    return kernelIdForNameDefault(this, name);
  }

  dispatchByName(name: string, request: Message, ctx: ExecutionContext): KernelReply {
    return dispatchByNameDefault(this, name, request, ctx);
  }

  private activeOrThrow(id: string): ActiveKernel {
    const active = this.kernels.get(id);
    if (active === undefined) throw ServerError.notFound("kernel", id);
    return active;
  }
}
