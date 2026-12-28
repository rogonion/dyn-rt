// md-uri-router-kernel domain, kernel subdomain (ADR 0018), port of
// libs/rust/runtime/md-uri-router-kernel/src/domain/kernel.rs: the in-band
// stamp address/boundaries, the envelope cache key, and the two role ports —
// `UriKernelRegistry` (pattern → kernel) and `KernelRouter` (kernel name →
// downstream dispatch) — plus the composite `UriRouterKernel` port whose
// routing flow is the free function `routeCell` (the Rust default method
// `route_cell`, ADR 0024: free function taking the port, like `serverHandle`
// in @dyn-rt/jupyter-server).
//
// TS adaptations: traits -> interfaces; `Arc<dyn Port>` collapses to the
// interface (single-threaded in-process server); Rust `Result` -> throw;
// `Option` -> `| undefined`. ASYNC-FIRST (ADR 0025): the dispatch seam
// `KernelRouter.route` (and so the composite `routeCell` flow) returns a
// Promise — a remote router shares one contract. The registry stays sync
// (pure in-memory lookup) like the Rust side.

import type { Document, MarkdownParser } from "@dyn-rt/markdown";
import { parseWith } from "@dyn-rt/markdown";
import { DirectiveCollector, Directives } from "@dyn-rt/md-directive";
import type { EntityMap, ExecuteRequest, Message } from "@dyn-rt/jupyter-protocol";
import { EXEC, parseExecuteRequest } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError, toServerError } from "@dyn-rt/jupyter-server";
import type { Uri } from "@dyn-rt/uri";
import { parse, uriToUriString } from "@dyn-rt/uri";
import { asMap } from "@dyn-rt/reflect";

import { MdUriRouterKernelError } from "../error.ts";
import { firstUnstamped, insertStamp, renderCell, stampChains, stampDirective } from "./directives.ts";

/**
 * The kernel-spec name the md-uri-router-kernel answers to. Routing a cell to
 * this name is refused (it would recurse into the proxy itself).
 */
export const KERNEL_SPEC_NAME = "dynrt";

/**
 * The absolute-URI address of the stamp directive the router inserts next to
 * the directive it routed: `dynrt://md-uri-router-kernel/proxied-by`. The
 * stamp is a pure-URI directive whose query carries `chain` (comma-separated
 * proxy instance ids, in hop order) and `target` (the stamped directive's
 * URI).
 */
export const STAMP_URI = "dynrt://md-uri-router-kernel/proxied-by";

let stampUriCached: Uri | undefined;

/** The parsed [`STAMP_URI`] (parsed once, Rust `LazyLock`). */
export function stampUri(): Uri {
  if (stampUriCached === undefined) {
    const reference = parse(STAMP_URI);
    if (!("Absolute" in reference)) {
      throw new Error("STAMP_URI must be an absolute URI");
    }
    stampUriCached = reference.Absolute;
  }
  return stampUriCached;
}

/** The html comment opening a stamped section (placed right before the routed directive's fence). */
export const STAMP_START_COMMENT = "<!--dynrt-stamp-start-->";

/** The html comment closing a stamped section (placed right after the stamp directive's fence). */
export const STAMP_END_COMMENT = "<!--dynrt-stamp-end-->";

/**
 * Envelope metadata key caching the cell's parsed directives as a JSON string
 * (`[{"uri":…,"format":…,"body":…}]`), written by the router so downstream
 * kernels need not re-parse the markdown. Uniform for in-process (EntityMap)
 * and wire (JSON metadata) transports.
 */
export const DIRECTIVES_CACHE_KEY = "dynrt.directives";

/**
 * PORT: the registry mapping (uri pattern, format) pairs to kernel spec
 * names. Override-able: the router holds the registry and exposes it, so a
 * caller can swap in its own implementation; the default is
 * `PatternUriKernelRegistry`.
 *
 * Registration declares dimensions: `uriPatterns` (strings parsed by
 * @dyn-rt/uri-matcher) and/or `formats` (code-block type tokens). At least
 * one dimension is required. Matching an entry: within a dimension it is XOR
 * (any pattern matches / format membership); across dimensions it is AND
 * (when both are declared, both must match the SAME directive). Entries are
 * tried in registration order; the first match wins.
 */
export interface UriKernelRegistry {
  /** Registers `kernel` for the given uri patterns and/or formats. Throws `MdUriRouterKernelError`. */
  register(uriPatterns: string[], formats: string[], kernel: string): void;

  /** Convenience: register by a single uri pattern only. */
  registerUri(pattern: string, kernel: string): void;

  /** Convenience: register by a single format only. */
  registerFormat(format: string, kernel: string): void;

  /** Finds the kernel for a directive's absolute `uri` + `format` token (`undefined` when none matches). */
  find(uri: Uri, format: string): string | undefined;

  /** Number of registered entries. */
  len(): number;

  /** Whether the registry is empty. */
  isEmpty(): boolean;
}

/**
 * PORT: the server-side kernel registry the router proxies into.
 * Implementation: `ServerKernelRouter` over the jupyter-server's kernel
 * manager — so downstream kernels are ordinary server kernels, addressed by
 * kernelspec name and speaking the same `KernelBackend` port as
 * session-bound kernels.
 */
export interface KernelRouter {
  /**
   * Forwards one original client `message` to the running kernel of spec
   * `kernelName` (starting it if needed) and returns its reply. This is
   * exactly the server's normal dispatch path — the downstream kernel cannot
   * tell it was proxied. Throws `ServerError`.
   */
  route(kernelName: string, message: Message, ctx: ExecutionContext): Promise<KernelReply>;
}

/**
 * PORT (composite, ADR 0024): what it means to BE a md-uri-router-kernel — a
 * middleware `KernelBackend` (ADR 0022: it stamps and routes, it never
 * executes) that routes each cell's first UN-stamped directive to another
 * kernel through a `KernelRouter`, resolving the target with a
 * `UriKernelRegistry`. The role ports stay separate; this interface bundles
 * them, and the routing flow is the free function `routeCell` below. The
 * default adapter is `DefaultMdUriRouterKernel`.
 */
export interface UriRouterKernel extends KernelBackend {
  /** The downstream dispatch port (the server-side kernel manager by default). */
  router(): KernelRouter;

  /** The pattern → kernel registry (shared by reference — override-able wholesale or entry by entry). */
  registry(): UriKernelRegistry;

  /** This proxy instance's id (stamped into the proxy chain). */
  instanceId(): string;

  /** The markdown parser used to read and stamp the cell. */
  parser(): MarkdownParser;

  /**
   * Hook called with the forwarded message (stamped code) and the stamped
   * code string, just before routing. Optional — when absent it is a no-op;
   * the default adapter implements it to write the `dynrt.directives` envelope
   * cache.
   */
  onForwarded?(forwarded: Message, stampedCode: string): void;
}

/**
 * The routing flow (the Rust default method `route_cell`): parse the cell,
 * take the first UN-stamped directive (the routing target), resolve it via
 * the registry (self-route refused), stamp it in-band, re-render the cell, run
 * the `onForwarded` hook, and forward the original message through the router.
 * When the cell comes back (multi-hop), the next un-stamped directive is
 * routed; only when ALL directives are stamped is there nothing left to route —
 * which is also the loop guard.
 */
export async function routeCell(kernel: UriRouterKernel, request: Message, ctx: ExecutionContext): Promise<KernelReply> {
  const content = asMap(request.envelope.content);
  if (content === undefined) {
    throw ServerError.invalidRequest("execute_request content is not a map");
  }
  let exec: ExecuteRequest;
  try {
    exec = parseExecuteRequest(content);
  } catch (err) {
    throw toServerError(err);
  }

  const instanceId = kernel.instanceId();
  const registry = kernel.registry();

  // parse the cell once; the tree stays alive for the stamp insertion
  const collector = new DirectiveCollector();
  let root: Document;
  try {
    root = parseWith(kernel.parser(), exec.code, [collector]);
  } catch (err) {
    throw ServerError.kernel(err instanceof Error ? err.message : String(err));
  }
  const set = Directives.fromDirectives(collector.directives);

  // the routing target: the first UN-stamped directive. When the cell comes
  // back (multi-hop), that is the NEXT directive; only when ALL directives
  // are stamped is there nothing left to route — which is also the loop guard
  // (every hop stamps one directive, so a cycle terminates in an error instead
  // of looping).
  const first = firstUnstamped(set);
  if (first === undefined) {
    throw ServerError.kernel(MdUriRouterKernelError.noMatchingKernel(set.isEmpty() ? "cell has no directives to route on" : "all directives are already stamped; nothing left to route").message);
  }

  // resolve the kernel through the registry
  const found = registry.find(first.uri, first.format);
  let target: string;
  if (found === undefined) {
    throw ServerError.kernel(MdUriRouterKernelError.noMatchingKernel(`no registry entry matches uri ${uriToUriString(first.uri)} format ${first.format}`).message);
  } else if (found === KERNEL_SPEC_NAME) {
    throw ServerError.kernel(MdUriRouterKernelError.selfRoute(found).message);
  } else {
    target = found;
  }

  // stamp the routed directive: chain = latest chain + this instance
  const chains = stampChains(set);
  const chain = chains.length > 0 ? [...chains[chains.length - 1]!] : [];
  chain.push(instanceId);
  const stamp = stampDirective(chain, first.uri);
  try {
    insertStamp(root, first, stamp);
  } catch (err) {
    throw ServerError.kernel(err instanceof Error ? err.message : String(err));
  }
  let newCode: string;
  try {
    newCode = renderCell(kernel.parser(), root);
  } catch (err) {
    throw ServerError.kernel(err instanceof Error ? err.message : String(err));
  }

  // forward the ORIGINAL message with the stamped code
  const forwarded: Message = {
    envelope: {
      ...request.envelope,
      metadata: { ...request.envelope.metadata } satisfies EntityMap,
      content: { ...content, [EXEC.CODE]: newCode } satisfies EntityMap,
    },
    channel: request.channel,
  };
  kernel.onForwarded?.(forwarded, newCode);

  const reply = await kernel.router().route(target, forwarded, ctx);
  if (exec.silent) {
    reply.broadcasts = [];
  }
  return reply;
}
