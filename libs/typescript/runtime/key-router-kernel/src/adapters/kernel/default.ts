// The DEFAULT [`KeyRouterKernel`] adapter (ADR 0024), port of
// libs/rust/runtime/key-router-kernel/src/adapters/kernel/default.rs: the
// key-router middleware itself. The resolve flow is the composite port's
// `resolveCell` free function (find lookup directive -> resolve via registry
// -> inject -> re-render -> route back to `dynrt`); this adapter adds the
// concrete parser, the shared router slot, the bookkeeping counters, and the
// `KernelBackend` glue.

import type { Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, PROTOCOL_VERSION, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import { MicromarkParser } from "@dyn-rt/markdown";
import type { MarkdownParser } from "@dyn-rt/markdown";
import type { ExecutionContext, KernelInfo, KernelReply, LanguageInfo } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarBool } from "@dyn-rt/reflect";

import type { KeyRouterKernel, KernelRouter, RouterSlot } from "../../domain/kernel.ts";
import { newRouterSlot, resolveCell } from "../../domain/kernel.ts";
import type { LookupRegistry } from "../../domain/processor.ts";
import { DefaultLookupRegistry } from "../registry.ts";

/**
 * The default key-router middleware kernel: resolves lookup directives (any
 * key kind, via the named lookup processor) and sends the cell back to the
 * `dynrt` router with the resolved directive injected.
 */
export class DefaultKeyRouterKernel implements KeyRouterKernel {
  private readonly parserValue: MarkdownParser = MicromarkParser.new();
  private readonly registryValue: LookupRegistry;
  private readonly routerSlotValue: RouterSlot;
  private executionCountValue = 0;
  private interruptedFlag = false;
  private readonly shutdownsList: boolean[] = [];

  private constructor(registry: LookupRegistry, routerSlot: RouterSlot) {
    this.registryValue = registry;
    this.routerSlotValue = routerSlot;
  }

  /**
   * `router` may be wired later via `setRouter` (after the server is
   * composed); `registry` is shared across instances.
   */
  static new(registry: LookupRegistry, router?: KernelRouter): DefaultKeyRouterKernel {
    return new DefaultKeyRouterKernel(registry, { current: router });
  }

  /**
   * Shares the router slot with the provisioner: `wireRouter` sets it once
   * and every launched kernel sees it.
   */
  static withSharedRouter(registry: LookupRegistry, routerSlot: RouterSlot): DefaultKeyRouterKernel {
    return new DefaultKeyRouterKernel(registry, routerSlot);
  }

  /** A kernel with a fresh registry and an empty router slot. */
  static empty(): DefaultKeyRouterKernel {
    return new DefaultKeyRouterKernel(DefaultLookupRegistry.new(), newRouterSlot());
  }

  /** The shared lookup registry as a handle (register/remove/names through it). */
  registryHandle(): LookupRegistry {
    return this.registryValue;
  }

  /** Wires the router used to send resolved cells back to `dynrt`. */
  setRouter(router: KernelRouter): void {
    this.routerSlotValue.current = router;
  }

  /** The current execution count (number of execute_requests handled). */
  executionCount(): number {
    return this.executionCountValue;
  }

  /** Whether an interrupt was requested since the last execution. */
  interrupted(): boolean {
    return this.interruptedFlag;
  }

  /** The shutdown/restart flags seen so far. */
  shutdowns(): readonly boolean[] {
    return this.shutdownsList;
  }

  // -- the composite KeyRouterKernel port --

  registry(): LookupRegistry {
    return this.registryValue;
  }

  routerSlot(): RouterSlot {
    return this.routerSlotValue;
  }

  parser(): MarkdownParser {
    return this.parserValue;
  }

  // -- KernelBackend --

  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "key-router-kernel",
      languageInfo: {
        name: "markdown",
        version: "dyn-rt",
        mimetype: "text/markdown",
        fileExtension: ".md",
      } satisfies LanguageInfo,
      banner: "key-router-kernel: resolve dynrt://key-router-kernel/lookup keys (any processor) and re-route",
    };
  }

  async handle(request: Message, ctx: ExecutionContext): Promise<KernelReply> {
    const msgType = request.envelope.header.msgType;
    switch (msgType) {
      case MSG.EXECUTE_REQUEST: {
        this.executionCountValue += 1;
        this.interruptedFlag = false;
        return await resolveCell(this, request, ctx);
      }
      case MSG.SHUTDOWN_REQUEST: {
        const content = asMap(request.envelope.content);
        const restart = (content !== undefined ? scalarBool(content["restart"]) : undefined) ?? false;
        this.shutdownsList.push(restart);
        return {
          reply: {
            envelope: replyEnvelope(request.envelope, MSG.SHUTDOWN_REPLY, { restart }),
            channel: Channel.Shell,
          },
          broadcasts: [],
        };
      }
      case MSG.INTERRUPT_REQUEST: {
        this.interruptedFlag = true;
        return {
          reply: {
            envelope: replyEnvelope(request.envelope, MSG.INTERRUPT_REPLY, {}),
            channel: Channel.Shell,
          },
          broadcasts: [],
        };
      }
      default:
        throw ServerError.invalidRequest(`key-router-kernel does not handle msg_type: ${msgType}`);
    }
  }

  async interrupt(): Promise<void> {
    this.interruptedFlag = true;
  }

  async shutdown(restart: boolean): Promise<void> {
    this.shutdownsList.push(restart);
  }
}
