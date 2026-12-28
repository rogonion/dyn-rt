// The fn-kernel kernel adapters for the jupyter-server (ADR 0018/0019/0024),
// port of libs/rust/runtime/fn-kernel/src/adapters/kernel/mod.rs:
//
// - `default.ts` — [`DefaultFnKernel`], the default [`FnKernel`] adapter (the
//   leaf kernel over a shared `FnRegistry` + `FnContext`).
// - [`FnKernelProvisioner`] — a `KernelProvisioner` launching
//   `DefaultFnKernel` leaves under the `fn` kernelspec, all sharing one
//   registry + ctx. Plus [`registerOn`] to register the spec on an
//   md-uri-router-kernel provisioner — its `uri_patterns` metadata seeds the
//   router's `UriKernelRegistry`, so the `dynrt` router kernel routes
//   `dynrt://fn-kernel/**` directives here AND sessions can bind `fn`
//   directly.
//
// TS adaptation: `registerOn` takes the router provisioner STRUCTURALLY
// (just its `registerKernel` method), so @dyn-rt/md-uri-router-kernel stays a
// dev/test-only concern and is not a hard dependency of this package.

import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import type { KernelBackend, KernelProvisioner, KernelSpec } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";

import { FnContext } from "../../domain/ctx.ts";
import type { FnRegistry } from "../../domain/kernel.ts";
import { KERNEL_AUTHORITY } from "../../domain/kernel.ts";
import { DefaultFnKernel } from "./default.ts";

export * from "./default.ts";

/** The kernelspec name the fn kernel answers to. */
export const FN_SPEC_NAME = "fn";

/**
 * The uri pattern under which all of this kernel's op directives live
 * (`dynrt://fn-kernel/**` — invoke + ctx ops).
 */
export const FN_URI_PATTERN = "dynrt://fn-kernel/**";

/** Launches `DefaultFnKernel`s sharing `registry` and `ctx`. */
export class FnKernelProvisioner implements KernelProvisioner {
  private readonly registryValue: FnRegistry;
  private readonly ctxValue: FnContext;

  constructor(registry: FnRegistry, ctx: FnContext) {
    this.registryValue = registry;
    this.ctxValue = ctx;
  }

  static new(registry: FnRegistry, ctx: FnContext): FnKernelProvisioner {
    return new FnKernelProvisioner(registry, ctx);
  }

  /** The shared registry (manage it here: register / remove / merge — visible to every launched kernel, even after launch). */
  registry(): FnRegistry {
    return this.registryValue;
  }

  /** The shared session context. */
  ctx(): FnContext {
    return this.ctxValue;
  }

  /**
   * The kernelspec this provisioner serves; its metadata declares the
   * `uri_patterns` the router registry seeds from.
   */
  static spec(): KernelSpec {
    return {
      name: FN_SPEC_NAME,
      displayName: "TypeScript functions (dyn-rt)",
      language: "typescript",
      metadata: {
        uri_patterns: [FN_URI_PATTERN],
        tags: ["fn", "local"],
        capabilities: ["execute", "stream"],
        authority: KERNEL_AUTHORITY,
      },
    };
  }

  listSpecs(): KernelSpec[] {
    return [FnKernelProvisioner.spec()];
  }

  async launch(kernelName: string, _notebookMetadata?: EntityMap): Promise<KernelBackend> {
    if (kernelName !== FN_SPEC_NAME) {
      throw ServerError.unknownKernel(kernelName);
    }
    return DefaultFnKernel.new(this.registryValue, this.ctxValue);
  }
}

/** The structural slice of an md-uri-router-kernel provisioner that `registerOn` needs. */
export interface RouterProvisioner {
  registerKernel(spec: KernelSpec, factory: () => KernelBackend): void;
}

/**
 * Registers the `fn` spec on an md-uri-router-kernel provisioner, so the
 * `dynrt` router kernel can route to it (the spec's `uri_patterns` seed the
 * shared router registry) and sessions can bind `fn` directly.
 */
export function registerOn(router: RouterProvisioner, registry: FnRegistry, ctx: FnContext): void {
  router.registerKernel(FnKernelProvisioner.spec(), () => DefaultFnKernel.new(registry, ctx));
}
