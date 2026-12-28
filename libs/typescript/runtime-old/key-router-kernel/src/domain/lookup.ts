// key-router-kernel domain, lookup (ADR 0018/0019/0023), port of
// libs/rust/runtime/key-router-kernel/src/domain/lookup.rs: the
// `dynrt://key-router-kernel/lookup` directive GRAMMAR — discovery
// (`findLookupDirective`, `isLookup`), payload parsing into
// [`LookupRequest`] (`parseLookup`), resolution against the
// [`LookupRegistry`] port (`resolveLookup`), and AST injection of the
// resolved directive as a new un-stamped fence (`injectDirective`).
//
// TS adaptation: the comrak arena AST becomes the mdast tree
// (@dyn-rt/markdown) — plain mutable objects, no arena; injection is a
// `children.splice(...)` right after the lookup fence's code node.

import type { Document, Node } from "@dyn-rt/markdown";
import type { Directive, Directives } from "@dyn-rt/md-directive";
import { parseCodeInfo, sameTarget } from "@dyn-rt/md-directive";
import { asMap, mapGet, reflectClone, scalarString } from "@dyn-rt/reflect";
import { hostToUriString, pathToUriString, uriToUriString } from "@dyn-rt/uri";

import { errorMessage, KeyRouterError } from "../error.ts";
import { HASHMAP_PROCESSOR, KERNEL_AUTHORITY, LookupKey } from "./kernel.ts";
import type { ResolvedDirective } from "./kernel.ts";
import type { LookupRegistry } from "./processor.ts";

/**
 * A parsed lookup directive payload: the processor `type` (default
 * `"hashmap"`) and the `key` (any reflect value, wrapped as a [`LookupKey`]).
 */
export interface LookupRequest {
  processorType: string;
  key: LookupKey;
}

/** Whether `directive` is addressed to this kernel (authority `key-router-kernel`). */
function isOurs(directive: Directive): boolean {
  return directive.uri.authority !== null && hostToUriString(directive.uri.authority.host) === KERNEL_AUTHORITY;
}

/**
 * Finds the first directive addressed to this kernel (authority
 * `key-router-kernel`), if any.
 */
export function findLookupDirective(set: Directives): Directive | undefined {
  return set.asSlice().find((d) => isOurs(d));
}

/** Whether `directive` is the lookup op (`/lookup`). */
export function isLookup(directive: Directive): boolean {
  return isOurs(directive) && pathToUriString(directive.uri.path) === "/lookup";
}

/**
 * Parses the lookup directive's payload into a [`LookupRequest`]: `key`
 * (required, any value) and optional `type` (string, default `"hashmap"`).
 */
export function parseLookup(directive: Directive): LookupRequest {
  let tree: unknown;
  try {
    tree = directive.bodyReflect();
  } catch (err) {
    throw KeyRouterError.lookupParse(errorMessage(err));
  }
  if (tree === undefined) {
    throw KeyRouterError.lookupParse("lookup directive has no body (needs key)");
  }
  const map = asMap(tree);
  if (map === undefined) {
    throw KeyRouterError.lookupParse("lookup payload is not a table");
  }
  const key = mapGet(map, "key");
  if (key === undefined) {
    throw KeyRouterError.lookupParse("lookup payload lacks a key");
  }
  const processorType = scalarString(mapGet(map, "type")) ?? HASHMAP_PROCESSOR;
  return { processorType, key: LookupKey.fromReflect(reflectClone(key)) };
}

/**
 * Resolves the lookup directive against `registry` to the directive to
 * inject. `UnknownProcessor` for an unregistered `type`, `UnknownReference`
 * when no entry matches the key.
 */
export function resolveLookup(directive: Directive, registry: LookupRegistry): ResolvedDirective {
  const request = parseLookup(directive);
  if (!registry.hasProcessor(request.processorType)) {
    throw KeyRouterError.unknownProcessor(request.processorType);
  }
  const found = registry.lookup(request.processorType, request.key);
  if (found === undefined) {
    throw KeyRouterError.unknownReference(request.key.stableString());
  }
  return found;
}

/** The mdast info string of a code node: `lang` + `meta` joined back. */
function codeInfo(node: Node): string {
  const code = node as { lang?: string | null; meta?: string | null };
  return [code.lang ?? "", code.meta ?? ""].filter((s) => s !== "").join(" ");
}

/**
 * Finds the AST node of `target`'s fenced block (first code block whose info
 * string parses to the same uri + format) — depth-first, like comrak's
 * `descendants()`.
 */
function directiveNode(root: Document, target: Directive): { parent: Node[]; index: number } | undefined {
  const walk = (children: Node[]): { parent: Node[]; index: number } | undefined => {
    for (let i = 0; i < children.length; i++) {
      const node = children[i]!;
      if (node.type === "code") {
        const parsed = parseCodeInfo(codeInfo(node));
        if (parsed !== undefined && parsed.format === target.format && sameTarget(parsed.uri, target.uri)) {
          return { parent: children, index: i };
        }
      }
      const grand = (node as { children?: Node[] }).children;
      if (grand !== undefined) {
        const found = walk(grand);
        if (found !== undefined) {
          return found;
        }
      }
    }
    return undefined;
  };
  return walk(root.children);
}

/**
 * Injects `resolved` as a new fenced block right after `after`'s fence — the
 * injected directive is UN-stamped, so the router routes it on the next hop.
 */
export function injectDirective(root: Document, after: Directive, resolved: ResolvedDirective): void {
  const found = directiveNode(root, after);
  if (found === undefined) {
    throw KeyRouterError.markdown(`lookup directive fence not found in AST: ${uriToUriString(after.uri)}`);
  }
  // mdast splits the info string at the first whitespace: `lang` = format,
  // `meta` = the URI — joining them back reconstructs `<format> <uri>`
  const formatToken = resolved.format;
  const uriToken = resolved.uri;
  const block = {
    type: "code",
    lang: formatToken,
    meta: uriToken,
    value: resolved.body,
  } as Node;
  found.parent.splice(found.index + 1, 0, block);
}
