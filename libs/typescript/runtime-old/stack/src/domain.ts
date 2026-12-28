// dyn-rt-stack domain: the composed runtime as a set of port handles.
// Port of libs/rust/runtime/stack/src/domain.rs.
//
// The `Stack`: what it means to be a composed dyn-rt runtime — one jupyter
// server + one jupyter client + the kernel provisioner and kernel registries,
// every piece behind a shared handle so any of them can be swapped at
// initialization (ADR 0024).
//
// TS adaptation: Rust `Arc<dyn Port>` collapses to a plain reference (TS
// objects are reference types), so the `Arc::clone()`-returning getters just
// return the held reference — the same object identity the Rust `Arc::ptr_eq`
// checks observe.

import type { Client } from "@dyn-rt/jupyter-client";
import type { FnContext, FnRegistry } from "@dyn-rt/fn-kernel";
import type { Server } from "@dyn-rt/jupyter-server";
import type { LookupRegistry } from "@dyn-rt/key-router-kernel";
import type { MdUriRouterKernelProvisioner } from "@dyn-rt/md-uri-router-kernel";

/**
 * A composed dyn-rt runtime. Built by `composeDefaultStack()` (full
 * defaults) or `StackBuilder` (override any piece); the parts are ports held
 * by reference, so holding a `Stack` is enough to drive the whole runtime from
 * a program.
 */
export class Stack {
  private readonly serverHandle: Server;
  private readonly clientHandle: Client;
  private readonly routerProvisionerValue: MdUriRouterKernelProvisioner | undefined;
  private readonly fnRegistryValue: FnRegistry | undefined;
  private readonly fnContextValue: FnContext | undefined;
  private readonly keyRegistryValue: LookupRegistry | undefined;

  private constructor(
    server: Server,
    client: Client,
    routerProvisioner: MdUriRouterKernelProvisioner | undefined,
    fnRegistry: FnRegistry | undefined,
    fnContext: FnContext | undefined,
    keyRegistry: LookupRegistry | undefined,
  ) {
    this.serverHandle = server;
    this.clientHandle = client;
    this.routerProvisionerValue = routerProvisioner;
    this.fnRegistryValue = fnRegistry;
    this.fnContextValue = fnContext;
    this.keyRegistryValue = keyRegistry;
  }

  /** Compose a stack from its parts (Rust `pub(crate) from_parts`). */
  static fromParts(
    server: Server,
    client: Client,
    routerProvisioner: MdUriRouterKernelProvisioner | undefined,
    fnRegistry: FnRegistry | undefined,
    fnContext: FnContext | undefined,
    keyRegistry: LookupRegistry | undefined,
  ): Stack {
    return new Stack(server, client, routerProvisioner, fnRegistry, fnContext, keyRegistry);
  }

  // The jupyter server (any `Server` impl — the in-process
  // `DefaultJupyterServer` by default).
  server(): Server {
    return this.serverHandle;
  }

  // The jupyter client (any `Client` impl — a `DefaultJupyterClient` over an
  // `InProcessTransport` by default).
  client(): Client {
    return this.clientHandle;
  }

  // The router provisioner the server was built from, when the default
  // wiring was used — register further kernel specs on it
  // (`registerKernel`) and they are launchable/routable immediately.
  routerProvisioner(): MdUriRouterKernelProvisioner | undefined {
    return this.routerProvisionerValue;
  }

  // The fn registry shared by every launched fn-kernel — register
  // functions here (`registerFn` from `@dyn-rt/fn-kernel`).
  fnRegistry(): FnRegistry | undefined {
    return this.fnRegistryValue;
  }

  // The session `FnContext` shared by every launched fn-kernel (present when
  // the default wiring was used) — set ctx values in-program here; kernels
  // see them (e.g. a program-stored source value under a key).
  fnContext(): FnContext | undefined {
    return this.fnContextValue;
  }

  // The lookup registry shared by every launched key-router-kernel —
  // register lookups/processors here.
  keyRegistry(): LookupRegistry | undefined {
    return this.keyRegistryValue;
  }
}
