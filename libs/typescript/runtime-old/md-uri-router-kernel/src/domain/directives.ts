// md-uri-router-kernel domain, directives (ADR 0018), port of
// libs/rust/runtime/md-uri-router-kernel/src/domain/directives.rs: directive
// extraction and the in-band stamp helpers — building the stamp directive,
// reading stamps back (targets / chains), finding the first UN-stamped
// directive (the routing target), inserting the stamp into the AST right next
// to that directive (html-comment boundary + stamp fence), re-rendering the
// cell, and stripping stamped sections for downstream kernels that do not
// care about routing.
//
// TS adaptation: the comrak arena AST becomes the mdast tree
// (@dyn-rt/markdown) — plain mutable objects, no arena; a code node's info
// string is reconstructed from `lang` + `meta`, its literal is `value`, and
// insertion is a `children.splice(...)` next to the target node. One deliberate
// deviation from a literal code-node splice: the stamp fence is spliced as an
// `html` node carrying the RAW fence text, because mdast-util-to-markdown
// escapes `&` in a code node's meta as `\&` (comrak renders the info string
// verbatim), which would corrupt the stamp's `?chain=…&target=…` query in
// the rendered cell. Re-parsing the rendered cell reconstructs the fence as a
// code node, so round-trips (extract → stamp → render → extract) are
// unaffected.

import type { Document, MarkdownParser, Node } from "@dyn-rt/markdown";
import { MarkdownError } from "@dyn-rt/markdown";
import type { Directive, Directives } from "@dyn-rt/md-directive";
import { MdDirectiveError, adapters as directiveAdapters, parseCodeInfo, sameTarget, withParsed } from "@dyn-rt/md-directive";
import type { Uri } from "@dyn-rt/uri";
import { parse, queryPairs, uriBuilder, uriToUriString } from "@dyn-rt/uri";

import { MdUriRouterKernelError } from "../error.ts";
import { STAMP_END_COMMENT, STAMP_START_COMMENT, stampUri } from "./kernel.ts";

/** Parses `code` (a code cell's markdown) into its [`Directives`]. */
export function extractCell(parser: MarkdownParser, code: string): Directives {
  try {
    return withParsed(parser, code, (_root, set) => set);
  } catch (err) {
    if (err instanceof MdDirectiveError) {
      throw MdUriRouterKernelError.fromMdDirectiveError(err);
    }
    throw err;
  }
}

/**
 * Builds the pure-URI stamp directive for a routed directive: address
 * `dynrt://md-uri-router-kernel/proxied-by`, query `chain=<ids>` (comma
 * separated, hop order) and `target=<the stamped directive's uri>`.
 */
export function stampDirective(chain: string[], target: Uri): Directive {
  const uri = uriBuilder().scheme("dynrt").authorityHost("md-uri-router-kernel").pathSegments(["proxied-by"]).queryParam("chain", chain.join(",")).queryParam("target", uriToUriString(target)).build(); // throws UriError on the first recorded grammar error (Rust `expect("stamp uri is valid")`)
  return directiveAdapters.directivePure(uri, "text");
}

/** Reads one query param of a parsed uri (`undefined` when absent or unreadable). */
function queryParam(uri: Uri, key: string): string | undefined {
  let pairs: [string, string][] | undefined;
  try {
    pairs = queryPairs(uri);
  } catch {
    return undefined; // Rust `.ok().flatten()?`
  }
  if (pairs === undefined) {
    return undefined;
  }
  return pairs.find(([k]) => k === key)?.[1];
}

/** All stamp directives in the cell (address `dynrt://md-uri-router-kernel/proxied-by`). */
export function stampDirectives(set: Directives): Directive[] {
  return [...set.iter()].filter((d) => sameTarget(d.uri, stampUri()));
}

/// The `target` params of all stamp directives — the URIs of the already
/// routed (stamped) directives.
export function stampTargets(set: Directives): string[] {
  return stampDirectives(set)
    .map((s) => queryParam(s.uri, "target"))
    .filter((t): t is string => t !== undefined);
}

/// The `chain` params of all stamp directives (proxy instance ids, hop order).
export function stampChains(set: Directives): string[][] {
  return stampDirectives(set)
    .map((s) => queryParam(s.uri, "chain"))
    .filter((c): c is string => c !== undefined)
    .map((chain) => chain.split(",").filter((s) => s !== ""));
}

/** Whether `directive` is itself a stamp directive. */
export function isStampDirective(directive: Directive): boolean {
  return sameTarget(directive.uri, stampUri());
}

/** Whether `directive` is already stamped (some stamp targets its uri). */
export function isStamped(directive: Directive, set: Directives): boolean {
  const target = uriToUriString(directive.uri);
  return stampTargets(set).includes(target);
}

/**
 * All un-stamped, non-stamp directives, in document order (a lazy generator —
 * iterator helpers and `[...it]` / `.next()` apply). Stamp directives
 * themselves never count as routing targets.
 */
export function* unstamped(set: Directives): Generator<Directive, void, undefined> {
  const targets = stampTargets(set);
  for (const d of set.asSlice()) {
    if (!isStampDirective(d) && !targets.includes(uriToUriString(d.uri))) {
      yield d;
    }
  }
}

/**
 * The first un-stamped directive — the routing target. `undefined` when the
 * cell has no directive at all or every directive is stamped.
 */
export function firstUnstamped(set: Directives): Directive | undefined {
  const next = unstamped(set).next();
  return next.done ? undefined : next.value;
}

/**
 * Whether the cell has at least one non-stamp directive and ALL of them are
 * stamped (nothing left to route).
 */
export function allStamped(set: Directives): boolean {
  return set.asSlice().some((d) => !isStampDirective(d)) && firstUnstamped(set) === undefined;
}

/**
 * One stamped directive paired with its stamp: the routed directive, the
 * stamp directive, the stamp's chain (proxy instance ids, hop order), and the
 * directive's `index` — its position in the cell's extracted directive vec
 * (the vec index IS the occurrence identity for duplicate uri+format tags).
 */
export interface StampedDirective {
  /** The routed (now stamped) directive. */
  directive: Directive;
  /** Its stamp directive. */
  stamp: Directive;
  /** The stamp's chain. */
  chain: string[];
  /** Position of `directive` in the cell's directive vec. */
  index: number;
}

/**
 * Whether `directive`'s target equals the absolute `uri` string
 * (scheme+authority+path; query/fragment are data, not identity).
 */
function uriMatches(directive: Directive, uri: string): boolean {
  let target: Uri | undefined;
  try {
    const reference = parse(uri);
    if ("Absolute" in reference) {
      target = reference.Absolute;
    }
  } catch {
    return false; // invalid URI string
  }
  return target !== undefined && sameTarget(directive.uri, target);
}

/**
 * Un-stamped directives matching `uri` (scheme+authority+path) AND `format` —
 * a lazy generator; pair with `.enumerate()`-style indexing (spread first)
 * when the position in the cell's directive vec matters.
 */
export function* unstampedMatching(set: Directives, uri: string, format: string): Generator<Directive, void, undefined> {
  for (const d of unstamped(set)) {
    if (d.format === format && uriMatches(d, uri)) {
      yield d;
    }
  }
}

/**
 * Iterator over the stamped directive blocks of a cell: each stamp directive
 * paired with the directive its `target` param points at (first occurrence of
 * that uri; the returned `index` disambiguates duplicates).
 */
export function* stampedDirectives(set: Directives): Generator<StampedDirective, void, undefined> {
  const slice = set.asSlice();
  for (const stamp of stampDirectives(set)) {
    const target = queryParam(stamp.uri, "target");
    if (target === undefined) {
      continue;
    }
    const index = slice.findIndex((d) => uriToUriString(d.uri) === target);
    if (index < 0) {
      continue;
    }
    const chainParam = queryParam(stamp.uri, "chain");
    const chain = chainParam === undefined ? [] : chainParam.split(",").filter((s) => s !== "");
    yield { directive: slice[index]!, stamp, chain, index };
  }
}

/**
 * Stamped directive blocks whose target `uri` and the stamped directive's
 * `format` both match — lazy generator over [`StampedDirective`].
 */
export function* stampedMatching(set: Directives, uri: string, format: string): Generator<StampedDirective, void, undefined> {
  for (const s of stampedDirectives(set)) {
    if (s.directive.format === format && uriMatches(s.directive, uri)) {
      yield s;
    }
  }
}

/** The mdast info string of a code node: `lang` + `meta` joined back. */
function infoOf(node: Node): string {
  if (node.type !== "code") {
    return "";
  }
  const code = node as { lang?: string | null; meta?: string | null };
  return [code.lang ?? "", code.meta ?? ""].filter((s) => s !== "").join(" ");
}

/** Whether `node` is a code block whose info string parses to `target` (format equal + sameTarget). */
function isDirectiveNode(node: Node, target: Directive): boolean {
  if (node.type !== "code") {
    return false;
  }
  const parsed = parseCodeInfo(infoOf(node));
  return parsed !== undefined && parsed.format === target.format && sameTarget(parsed.uri, target.uri);
}

/** Depth-first search for `target`'s fenced block: the owning children array + index. */
function findDirectiveNode(children: Node[], target: Directive): { parent: Node[]; index: number } | undefined {
  for (let i = 0; i < children.length; i++) {
    const node = children[i]!;
    if (isDirectiveNode(node, target)) {
      return { parent: children, index: i };
    }
    const grand = (node as { children?: Node[] }).children;
    if (grand !== undefined) {
      const found = findDirectiveNode(grand, target);
      if (found !== undefined) {
        return found;
      }
    }
  }
  return undefined;
}

/**
 * Finds the index in `root.children` of the first top-level code block whose
 * info string parses to the same uri + format as `target` (`undefined` when
 * there is none).
 */
export function directiveNodeIndex(root: Document, target: Directive): number | undefined {
  for (let i = 0; i < root.children.length; i++) {
    if (isDirectiveNode(root.children[i]!, target)) {
      return i;
    }
  }
  return undefined;
}

/**
 * Inserts the stamp into the AST right next to `target`'s fence, wrapped in
 * the html-comment boundary:
 * `<!--dynrt-stamp-start-->` … target fence … stamp fence … `<!--dynrt-stamp-end-->`.
 *
 * TS adaptation (mdast splice): the comrak `insert_before`/`insert_after` pair
 * becomes two `splice`s on the owning children array — the start comment at
 * the target's index, then the stamp fence + end comment right after the
 * target node. The stamp fence itself is spliced as an `html` node carrying
 * the raw fence text (see the module header: a code node's meta would be
 * `&`-escaped on render).
 */
export function insertStamp(root: Document, target: Directive, stamp: Directive): void {
  const found = findDirectiveNode(root.children, target);
  if (found === undefined) {
    throw MdUriRouterKernelError.markdown(`target directive fence not found in AST: ${uriToUriString(target.uri)}`);
  }
  const stampFence = stamp.toFence().replace(/\n+$/, "");
  found.parent.splice(found.index, 0, { type: "html", value: STAMP_START_COMMENT } as Node);
  // after the first splice the target sits at index + 1; insert the stamp fence
  // and the end comment right after it
  found.parent.splice(found.index + 2, 0, { type: "html", value: stampFence } as Node, { type: "html", value: STAMP_END_COMMENT } as Node);
}

/** Renders the tree rooted at `root` back to markdown text. */
export function renderCell(parser: MarkdownParser, root: Document): string {
  try {
    return parser.render(root);
  } catch (err) {
    if (err instanceof MarkdownError) {
      throw MdUriRouterKernelError.markdown(err.message);
    }
    throw err;
  }
}

/** Whether `node` belongs to a stamped section (boundary comment, stamp fence, or stamped target fence). */
function isMarkedNode(node: Node, targets: string[]): boolean {
  if (node.type === "html") {
    const value = (node as { value?: unknown }).value;
    return typeof value === "string" && (value.includes("dynrt-stamp-start") || value.includes("dynrt-stamp-end"));
  }
  if (node.type === "code") {
    const parsed = parseCodeInfo(infoOf(node));
    if (parsed === undefined) {
      return false;
    }
    if (sameTarget(parsed.uri, stampUri())) {
      return true;
    }
    // full-uri equality with a stamp target (query included), like Rust's `u == uri`
    return targets.some((t) => {
      try {
        const reference = parse(t);
        return "Absolute" in reference && uriToUriString(reference.Absolute) === uriToUriString(parsed.uri);
      } catch {
        return false;
      }
    });
  }
  return false;
}

/** Detaches every marked descendant from its parent's children array. */
function detachMarked(node: Node, targets: string[]): void {
  const children = (node as { children?: Node[] }).children;
  if (children === undefined) {
    return;
  }
  for (const child of [...children]) {
    detachMarked(child, targets);
  }
  const kept = children.filter((c) => !isMarkedNode(c, targets));
  if (kept.length !== children.length) {
    children.length = 0;
    children.push(...kept);
  }
}

/**
 * Parses `code`, detaches every stamped section (boundary comments, stamp
 * fences, and the stamped directive fences they target), and re-renders the
 * remaining markdown — for downstream kernels that want the cell without the
 * routing scaffolding.
 */
export function stripStamps(parser: MarkdownParser, code: string): string {
  let root: Document;
  try {
    root = parser.parse(code);
  } catch (err) {
    if (err instanceof MarkdownError) {
      throw MdUriRouterKernelError.markdown(err.message);
    }
    throw err;
  }
  const set = extractCell(parser, code);
  const targets = stampTargets(set);
  detachMarked(root, targets);
  return renderCell(parser, root);
}
