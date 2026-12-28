// The default dyn-rt stack (ADR 0024): in-process `DefaultJupyterServer` with
// the `dynrt` md-uri-router-kernel plus the `fn` and `key-router` specs
// registered on it, wired with `wireRouter`, plus a `DefaultJupyterClient`
// over an `InProcessTransport` on that server. `StackBuilder` exposes every
// piece as an override seam. Port of libs/rust/runtime/stack/src/application.rs.
//
// TS adaptation: the Rust `Arc` handles collapse to plain references (JS is
// single-threaded, so no `Send`/`Sync` concerns — same as the kernels).

import { DefaultJupyterClient, InProcessTransport } from "@dyn-rt/jupyter-client";
import type { Client } from "@dyn-rt/jupyter-client";
import { DefaultFnRegistry, FnContext, registerOn as registerFnOn } from "@dyn-rt/fn-kernel";
import type { FnRegistry } from "@dyn-rt/fn-kernel";
import type { Server } from "@dyn-rt/jupyter-server";
import { DefaultLookupRegistry, KeyRouterProvisioner, registerOn as registerKeyRouterOn, wireRouter } from "@dyn-rt/key-router-kernel";
import type { LookupRegistry } from "@dyn-rt/key-router-kernel";
import { registerManipulation } from "@dyn-rt/manipulation-kernel";
import { MdUriRouterKernelProvisioner, composeInProcessServer } from "@dyn-rt/md-uri-router-kernel";

import { Stack } from "./domain.ts";

// The full default stack: `composeDefaultStack()`.
export function composeDefaultStack(): Stack {
  return StackBuilder.new().build();
}

/**
 * Builder for a `Stack` with every piece overridable. Defaults: a fresh
 * `MdUriRouterKernelProvisioner` with the `fn` and `key-router` specs
 * registered on it, an in-process server composed over it, and an in-process
 * client on that server.
 */
export class StackBuilder {
  private provisionerValue: MdUriRouterKernelProvisioner | undefined;
  private fnRegistryValue: FnRegistry | undefined;
  private keyRegistryValue: LookupRegistry | undefined;
  private serverValue: Server | undefined;
  private clientValue: Client | undefined;
  private session: string;
  private usernameValue: string;

  private constructor() {
    this.provisionerValue = undefined;
    this.fnRegistryValue = undefined;
    this.keyRegistryValue = undefined;
    this.serverValue = undefined;
    this.clientValue = undefined;
    this.session = "dyn-rt-stack";
    this.usernameValue = "dyn-rt";
  }

  /** A builder with all defaults. */
  static new(): StackBuilder {
    return new StackBuilder();
  }

  /**
   * Take over the kernel set: register kernels on `provisioner` yourself
   * (`registerOn` from `@dyn-rt/fn-kernel` / `@dyn-rt/key-router-kernel`, or
   * `MdUriRouterKernelProvisioner.registerKernel` for fully custom specs).
   * With a custom provisioner the default `fn`/`key-router`
   * registration is skipped — the provisioner you pass is served as-is.
   */
  withProvisioner(provisioner: MdUriRouterKernelProvisioner): this {
    this.provisionerValue = provisioner;
    return this;
  }

  /**
   * The fn registry shared by every launched fn-kernel (default: a fresh
   * `DefaultFnRegistry`). Only seeds the default wiring — with
   * `withProvisioner`, register the `fn` spec with this registry
   * yourself. The handle is always exposed as `Stack.fnRegistry()`.
   */
  withFnRegistry(registry: FnRegistry): this {
    this.fnRegistryValue = registry;
    return this;
  }

  /**
   * The lookup registry shared by every launched key-router-kernel
   * (default: a `DefaultLookupRegistry` with the built-in `hashmap` and
   * `jsonpath` processors). Same rule as `withFnRegistry`; the handle is
   * always exposed as `Stack.keyRegistry()`.
   */
  withKeyRegistry(registry: LookupRegistry): this {
    this.keyRegistryValue = registry;
    return this;
  }

  /**
   * Use your own server — any `Server` impl, e.g. a
   * `DefaultJupyterServer.withParts(..)` with a custom contents service
   * or kernel manager. When no client is given, the default in-process
   * client is built over THIS server.
   */
  withServer(server: Server): this {
    this.serverValue = server;
    return this;
  }

  /**
   * Use your own client — any `Client` impl, e.g. a
   * `DefaultJupyterClient` over a custom `ClientTransport` (a wire
   * adapter) or over a different server.
   */
  withClient(client: Client): this {
    this.clientValue = client;
    return this;
  }

  // The envelope identity (session id / username) of the default client.
  withIdentity(session: string, username: string): this {
    this.session = session;
    this.usernameValue = username;
    return this;
  }

  build(): Stack {
    const customProvisioner = this.provisionerValue !== undefined;
    const provisioner = this.provisionerValue ?? MdUriRouterKernelProvisioner.new();
    const fnRegistry: FnRegistry = this.fnRegistryValue ?? DefaultFnRegistry.new();
    const keyRegistry: LookupRegistry = this.keyRegistryValue ?? DefaultLookupRegistry.new();

    // Default kernel registration — only on the default provisioner, so a
    // custom provisioner is served exactly as the caller configured it.
    const fnContext = FnContext.new();
    let keyProvisioner: KeyRouterProvisioner | undefined;
    if (!customProvisioner) {
      registerFnOn(provisioner, fnRegistry, fnContext.clone());
      // the manipulation.* actions live in the shared fn registry — no
      // separate spec; cells invoke them via dynrt://fn-kernel/invoke
      registerManipulation(fnRegistry);
      keyProvisioner = KeyRouterProvisioner.new(keyRegistry);
      registerKeyRouterOn(provisioner, keyProvisioner);
    }

    let server: Server;
    if (this.serverValue !== undefined) {
      server = this.serverValue;
    } else {
      const composed = composeInProcessServer(provisioner);
      if (keyProvisioner !== undefined) {
        wireRouter(composed.kernels, keyProvisioner);
      }
      server = composed;
    }

    const client: Client = this.clientValue ?? new DefaultJupyterClient(new InProcessTransport(server), this.session, this.usernameValue);

    return Stack.fromParts(server, client, provisioner, fnRegistry, customProvisioner ? undefined : fnContext, keyRegistry);
  }
}
