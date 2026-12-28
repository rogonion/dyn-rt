// The key-router-kernel kernel adapters for the jupyter-server
// (ADR 0018/0019/0023/0024), port of
// libs/rust/runtime/key-router-kernel/src/adapters/kernel/mod.rs:
//
// - `default.ts` — `DefaultKeyRouterKernel`, the default `KeyRouterKernel`
//   adapter (the middleware over a shared `LookupRegistry` + router slot).
// - `KeyRouterProvisioner` — serves the `key-router` kernelspec, launching
//   `DefaultKeyRouterKernel` middlewares that share one `LookupRegistry` and
//   one router slot.
// - `registerOn` — registers the spec on an md-uri-router-kernel provisioner
//   (taken STRUCTURALLY, like @dyn-rt/fn-kernel, so
//   @dyn-rt/md-uri-router-kernel stays a dev/test-only concern); its
//   `uri_patterns` metadata seeds the router's registry, so
//   `dynrt://key-router-kernel/**` directives route here AND sessions can
//   bind `key-router` directly.
// - `wireRouter` — after the server is composed, wires a router over the
//   server's kernel manager into the provisioner's shared slot, so resolved
//   cells can be sent back to `dynrt`.

import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import type { KernelBackend, KernelManager, KernelProvisioner, KernelSpec } from "@dyn-rt/jupyter-server";
import { ServerError, dispatchByName } from "@dyn-rt/jupyter-server";

import { KERNEL_AUTHORITY } from "../../domain/kernel.ts";
import type { KernelRouter, RouterSlot } from "../../domain/kernel.ts";
import { newRouterSlot } from "../../domain/kernel.ts";
import type { LookupRegistry } from "../../domain/processor.ts";
import { DefaultLookupRegistry } from "../registry.ts";
import { DefaultKeyRouterKernel } from "./default.ts";

export * from "./default.ts";

/** The kernelspec name sessions can bind directly. */
export const KEY_ROUTER_SPEC_NAME = "key-router";

/** The URI pattern the md-uri-router-kernel routes here: `dynrt://key-router-kernel/**`. */
export const KEY_ROUTER_URI_PATTERN = "dynrt://key-router-kernel/**";

/**
 * Launches key-router-kernel middlewares sharing one [`LookupRegistry`] and
 * one router slot. Manage the registry through `registry()`; wire the router
 * after composing the server with `wireRouter`.
 */
export class KeyRouterProvisioner implements KernelProvisioner {
  private readonly registryValue: LookupRegistry;
  private readonly routerSlotValue: RouterSlot;

  constructor(registry?: LookupRegistry, routerSlot?: RouterSlot) {
    this.registryValue = registry ?? DefaultLookupRegistry.new();
    this.routerSlotValue = routerSlot ?? newRouterSlot();
  }

  /** Rust `Default`: a provisioner over a fresh `DefaultLookupRegistry`. */
  static new(registry?: LookupRegistry): KeyRouterProvisioner {
    return new KeyRouterProvisioner(registry ?? DefaultLookupRegistry.new());
  }

  /**
   * The shared lookup registry (register/remove/names through it — visible
   * to every launched kernel, even after launch).
   */
  registry(): LookupRegistry {
    return this.registryValue;
  }

  /** The shared router slot the launched kernels route through. */
  routerSlot(): RouterSlot {
    return this.routerSlotValue;
  }

  /**
   * Wires the router the launched kernels use to send resolved cells back to
   * the `dynrt` router.
   */
  setRouter(router: KernelRouter): void {
    this.routerSlotValue.current = router;
  }

  /**
   * The kernelspec this provisioner serves; its metadata declares the
   * `uri_patterns` the md-uri-router-kernel registry seeds from.
   */
  static spec(): KernelSpec {
    return {
      name: KEY_ROUTER_SPEC_NAME,
      displayName: "Key router (dyn-rt)",
      language: "markdown",
      metadata: {
        uri_patterns: [KEY_ROUTER_URI_PATTERN],
        formats: ["toml", "json", "yaml"],
        tags: ["key-router", "lookup"],
        capabilities: ["route"],
        authority: KERNEL_AUTHORITY,
      },
    };
  }

  listSpecs(): KernelSpec[] {
    return [KeyRouterProvisioner.spec()];
  }

  async launch(kernelName: string, _notebookMetadata?: EntityMap): Promise<KernelBackend> {
    if (kernelName !== KEY_ROUTER_SPEC_NAME) {
      throw ServerError.unknownKernel(kernelName);
    }
    return DefaultKeyRouterKernel.withSharedRouter(this.registryValue, this.routerSlotValue);
  }
}

/** The structural slice of an md-uri-router-kernel provisioner that `registerOn` needs. */
export interface RouterProvisioner {
  registerKernel(spec: KernelSpec, factory: () => KernelBackend): void;
}

/**
 * Registers the `key-router` spec on an md-uri-router-kernel provisioner, so
 * the `dynrt` router kernel can route lookup directives to it (the spec's
 * `uri_patterns` seed the shared router registry) and sessions can bind
 * `key-router` directly. Launched kernels share `provisioner`'s registry and
 * router slot — wire the router afterwards with `wireRouter`.
 */
export function registerOn(router: RouterProvisioner, provisioner: KeyRouterProvisioner): void {
  const registry = provisioner.registry();
  const routerSlot = provisioner.routerSlot();
  router.registerKernel(KeyRouterProvisioner.spec(), () => DefaultKeyRouterKernel.withSharedRouter(registry, routerSlot));
}

/**
 * Wires a server-side router (over any kernel manager — the composed
 * server's `kernels` by default) into every kernel the provisioner launches —
 * call after composing the server. TS: the md-uri-router-kernel's
 * `ServerKernelRouter` collapses to a structural `KernelRouter` over
 * jupyter-server's `dispatchByName`.
 */
export function wireRouter(manager: KernelManager, provisioner: KeyRouterProvisioner): void {
  provisioner.setRouter({
    async route(kernelName, message, ctx) {
      return dispatchByName(manager, kernelName, message, ctx);
    },
  });
}
