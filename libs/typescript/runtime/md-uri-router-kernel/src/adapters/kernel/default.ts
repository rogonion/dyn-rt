// The DEFAULT `UriRouterKernel` adapter (ADR 0024), port of
// libs/rust/runtime/md-uri-router-kernel/src/adapters/kernel/default.rs: a
// pure proxy `KernelBackend` whose language is markdown. For each
// `execute_request` the `routeCell` flow parses the code string, takes the
// FIRST UN-STAMPED directive (uri + format token are the kernel config),
// resolves it against the `UriKernelRegistry`, stamps that directive in-band
// (html-comment boundary + pure-URI stamp directive with the proxy chain),
// re-renders the whole cell, and forwards the original message (with the
// stamped code) to the target kernel through the `KernelRouter` port. When
// the cell comes back, the next un-stamped directive is routed; only when ALL
// directives are stamped is there nothing left to route.
//
// This adapter only adds the concrete parser, the bookkeeping counters, and
// the `onForwarded` hook that writes the `dynrt.directives` envelope cache.

import { MicromarkParser } from "@dyn-rt/markdown";
import type { MarkdownParser } from "@dyn-rt/markdown";
import type { Directives } from "@dyn-rt/md-directive";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, PROTOCOL_VERSION, newMsgId, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelInfo, KernelReply, LanguageInfo } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, scalarBool } from "@dyn-rt/reflect";

import { cacheDirectives } from "../envelope_cache.ts";
import type { KernelRouter, UriKernelRegistry, UriRouterKernel } from "../../domain/kernel.ts";
import { routeCell } from "../../domain/kernel.ts";
import { extractCell } from "../../domain/directives.ts";

/** The package version reported in `kernel_info_reply` (Rust `env!("CARGO_PKG_VERSION")`). */
const PACKAGE_VERSION = "1.0.0";

/**
 * The default md-uri-router-kernel: a proxy over a server-side `KernelRouter`
 * with a `UriKernelRegistry` for pattern → kernel resolution.
 */
export class DefaultMdUriRouterKernel implements UriRouterKernel {
  private readonly parserInstance: MarkdownParser;
  private routerValue: KernelRouter;
  private registryValue: UriKernelRegistry;
  private readonly instanceIdValue: string;
  private executionCountValue = 0;
  private interruptedFlag = false;
  private readonly shutdownsList: boolean[] = [];

  private constructor(router: KernelRouter, registry: UriKernelRegistry) {
    this.parserInstance = MicromarkParser.new();
    this.routerValue = router;
    this.registryValue = registry;
    this.instanceIdValue = newMsgId();
  }

  /**
   * A proxying router kernel with the given registry (use
   * `PatternUriKernelRegistry.new()` for the default, or supply your own
   * `UriKernelRegistry`).
   */
  static new(router: KernelRouter, registry: UriKernelRegistry): DefaultMdUriRouterKernel {
    return new DefaultMdUriRouterKernel(router, registry);
  }

  /** The kernel's registry (shared by reference — register entries directly through it, or replace it wholesale with `setRegistry`). */
  registryHandle(): UriKernelRegistry {
    return this.registryValue;
  }

  /** Overrides the registry (e.g. a custom `UriKernelRegistry` impl). */
  setRegistry(registry: UriKernelRegistry): void {
    this.registryValue = registry;
  }

  /** The current execution count (number of `execute_request`s proxied). */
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

  // -- the composite UriRouterKernel port --

  router(): KernelRouter {
    return this.routerValue;
  }

  registry(): UriKernelRegistry {
    return this.registryValue;
  }

  instanceId(): string {
    return this.instanceIdValue;
  }

  parser(): MarkdownParser {
    return this.parserInstance;
  }

  onForwarded(forwarded: Message, stampedCode: string): void {
    // the cache must describe the FORWARDED (stamped) cell, so re-extract
    // from the rendered code rather than caching the pre-stamp parse
    let forwardedSet: Directives;
    try {
      forwardedSet = extractCell(this.parser(), stampedCode);
    } catch (err) {
      throw ServerError.kernel(err instanceof Error ? err.message : String(err));
    }
    try {
      cacheDirectives(forwarded.envelope.metadata, forwardedSet);
    } catch (err) {
      throw ServerError.kernel(err instanceof Error ? err.message : String(err));
    }
  }

  // -- KernelBackend --

  info(): KernelInfo {
    return {
      protocolVersion: PROTOCOL_VERSION,
      implementation: "dyn-rt-md-uri-router-kernel",
      languageInfo: {
        name: "markdown",
        version: PACKAGE_VERSION,
        mimetype: "text/markdown",
        fileExtension: ".md",
      } satisfies LanguageInfo,
      banner: "dyn-rt md-uri-router-kernel: routes the first un-stamped URI-tagged directive of each cell to a registered kernel",
    };
  }

  async handle(request: Message, ctx: ExecutionContext): Promise<KernelReply> {
    const msgType = request.envelope.header.msgType;
    switch (msgType) {
      case MSG.EXECUTE_REQUEST: {
        const reply = await routeCell(this, request, ctx);
        this.executionCountValue += 1;
        this.interruptedFlag = false;
        return reply;
      }
      case MSG.SHUTDOWN_REQUEST: {
        const content = asMap(request.envelope.content);
        const restart = (content !== undefined ? scalarBool(content["restart"]) : undefined) ?? false;
        this.shutdownsList.push(restart);
        const replyContent: EntityMap = { restart };
        return {
          reply: {
            envelope: replyEnvelope(request.envelope, MSG.SHUTDOWN_REPLY, replyContent),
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
        throw ServerError.invalidRequest(`md-uri-router-kernel does not handle msg_type: ${msgType}`);
    }
  }

  async interrupt(): Promise<void> {
    this.interruptedFlag = true;
  }

  async shutdown(restart: boolean): Promise<void> {
    this.shutdownsList.push(restart);
  }
}
