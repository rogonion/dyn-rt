// The md-uri-router-kernel kernel adapters for the jupyter-server (ADR 0024:
// the DEFAULT implementations of the domain ports), port of
// libs/rust/runtime/md-uri-router-kernel/src/adapters/kernel/mod.rs:
//
// - `default.ts` — `DefaultMdUriRouterKernel`, the default `UriRouterKernel`
//   adapter (a pure proxy `KernelBackend`).
// - `pattern_registry.ts` — `PatternUriKernelRegistry`, the default
//   `UriKernelRegistry` (uri-matcher patterns + format tokens).
// - `ServerKernelRouter` (this file) — the `KernelRouter` port over the
//   server's kernel manager: downstream kernels are ordinary server kernels
//   (start-or-get by spec name, then the normal dispatch path).
// - `MdUriRouterKernelProvisioner` (this file) — launches
//   `DefaultMdUriRouterKernel` proxies for the `dynrt` spec and delegates any
//   other registered spec (fn, …) to its factory. It owns the shared
//   `UriKernelRegistry`: `registerKernel` seeds it from the spec's
//   `uri_patterns` / `formats` metadata, and callers can also register entries
//   directly via `registry()`.
// - `composeLocalServer` (this file) — wires the two together (the
//   provisioner needs the manager as its router; the manager needs the
//   provisioner).

import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelManager, KernelProvisioner, KernelReply, KernelSpec } from "@dyn-rt/jupyter-server";
import { DefaultJupyterServer, ServerError, dispatchByName } from "@dyn-rt/jupyter-server";
import type { DefaultKernelManager } from "@dyn-rt/jupyter-server";
import { asSequence, scalarString } from "@dyn-rt/reflect";

import type { KernelRouter, UriKernelRegistry } from "../../domain/kernel.ts";
import { KERNEL_SPEC_NAME, STAMP_URI } from "../../domain/kernel.ts";
import { DefaultMdUriRouterKernel } from "./default.ts";
import { PatternUriKernelRegistry } from "./pattern_registry.ts";

/** A factory producing one fresh kernel backend per launch. */
export type BackendFactory = () => KernelBackend;

/**
 * The `KernelRouter` port over any jupyter-server `KernelManager` (the
 * `DefaultKernelManager` by default): routes by spec name through the port's
 * `dispatchByName` free function, so a custom kernel manager works unchanged.
 */
export class ServerKernelRouter<M extends KernelManager = DefaultKernelManager> implements KernelRouter {
  private readonly manager: M;

  constructor(manager: M) {
    this.manager = manager;
  }

  static new<M extends KernelManager>(manager: M): ServerKernelRouter<M> {
    return new ServerKernelRouter(manager);
  }

  async route(kernelName: string, message: Message, ctx: ExecutionContext): Promise<KernelReply> {
    return dispatchByName(this.manager, kernelName, message, ctx);
  }
}

/** Reads a string array from a kernelspec metadata map, empty when absent. */
function specMetaStrings(metadata: EntityMap, key: string): string[] {
  const seq = asSequence(metadata[key]);
  if (seq === undefined) {
    return [];
  }
  return seq.map(scalarString).filter((s): s is string => s !== undefined);
}

/** One extra registered spec + its factory. */
interface ExtraEntry {
  spec: KernelSpec;
  factory: BackendFactory;
}

/**
 * Launches md-uri-router-kernel proxies under the `dynrt` spec; other
 * registered specs (fn, …) launch through their factories and are directly
 * addressable by the server as normal kernels.
 */
export class MdUriRouterKernelProvisioner implements KernelProvisioner {
  private readonly specName: string = KERNEL_SPEC_NAME;
  private routerValue: KernelRouter | undefined;
  private readonly registryValue: UriKernelRegistry = new PatternUriKernelRegistry();
  private readonly extras: ExtraEntry[] = [];

  static new(): MdUriRouterKernelProvisioner {
    return new MdUriRouterKernelProvisioner();
  }

  /**
   * The shared uri kernel registry the router kernels use (register entries
   * directly, or seed them via `registerKernel`'s spec metadata).
   */
  registry(): UriKernelRegistry {
    return this.registryValue;
  }

  /**
   * Wires the server-side router the md-uri-router-kernel proxies into (call
   * after the server is built — see `composeLocalServer`).
   */
  setRouter(router: KernelRouter): void {
    this.routerValue = router;
  }

  /**
   * Registers another kernelspec (e.g. `fn`) with a factory — the server
   * can then launch it directly AND the router can route to it. The spec's
   * `uri_patterns` / `formats` metadata seed the shared registry. Throws
   * `MdUriRouterKernelError` when a pattern is invalid.
   */
  registerKernel(spec: KernelSpec, factory: BackendFactory): void {
    const patterns = specMetaStrings(spec.metadata, "uri_patterns");
    const formats = specMetaStrings(spec.metadata, "formats");
    if (patterns.length > 0 || formats.length > 0) {
      this.registry().register(patterns, formats, spec.name);
    }
    this.extras.push({ spec, factory });
  }

  listSpecs(): KernelSpec[] {
    const specs: KernelSpec[] = [
      {
        name: this.specName,
        displayName: "dyn-rt (markdown URI router kernel)",
        language: "markdown",
        metadata: { stamp_uri: STAMP_URI },
      },
    ];
    for (const extra of this.extras) {
      specs.push(extra.spec);
    }
    return specs;
  }

  async launch(kernelName: string, _notebookMetadata?: EntityMap): Promise<KernelBackend> {
    if (kernelName === this.specName) {
      const router = this.routerValue;
      if (router === undefined) {
        throw ServerError.adapter("md-uri-router-kernel provisioner has no router wired (use compose_local_server)");
      }
      return DefaultMdUriRouterKernel.new(router, this.registryValue);
    }
    const extra = this.extras.find((e) => e.spec.name === kernelName);
    if (extra !== undefined) {
      return extra.factory();
    }
    throw ServerError.unknownKernel(kernelName);
  }
}

/**
 * Builds a `DefaultJupyterServer` whose provisioner serves the `dynrt`
 * md-uri-router-kernel proxy plus any specs registered on `provisioner`,
 * with the router wired.
 */
export function composeLocalServer(provisioner: MdUriRouterKernelProvisioner): DefaultJupyterServer {
  const server = DefaultJupyterServer.new(provisioner);
  provisioner.setRouter(new ServerKernelRouter(server.kernels));
  return server;
}
