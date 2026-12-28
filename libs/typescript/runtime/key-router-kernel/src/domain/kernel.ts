// key-router-kernel domain, kernel subdomain (ADR 0018/0019/0023/0024), port
// of libs/rust/runtime/key-router-kernel/src/domain/kernel.rs: the op URIs
// the middleware answers to, the hashable lookup key, the resolved-directive
// model, and the composite [`KeyRouterKernel`] port (what it means to BE a
// key-router-kernel). A routed code cell carries a lookup directive:
//
// ```toml
// # fenced as: ```toml dynrt://key-router-kernel/lookup
// type = "jsonpath"        # optional lookup processor; default "hashmap"
// key = "$.refs.add"       # ANY hashable value (string, number, bool, …)
// ```
//
// The `key` is resolved against the shared [`LookupRegistry`] using the named
// [`LookupProcessor`]; the matched entry's [`ResolvedDirective`] is injected
// into the cell as a new un-stamped fence, and the cell goes back to the
// `dynrt` router.
//
// TS adaptations: traits -> interfaces; the trait default method
// `resolve_cell` becomes the free function `resolveCell` taking the port as
// first argument (ADR 0024, same pattern as jupyter-server's ports);
// `Arc<Mutex<Option<Arc<dyn KernelRouter>>>>` collapses to a mutable
// [`RouterSlot`] object (TS objects are references, single-threaded server);
// `Box<dyn Reflect>` collapses to `unknown`; Rust `Result` -> throw
// [`KeyRouterError`]. The Rust `ReflectKey` trait (native Hash+Eq over reflect
// values) collapses to [`LookupKey`]: equality via reflect's `areEqual` and
// hashing via a kind-discriminating canonical string built on `stableString`
// (plain `stableString` alone would conflate `42` and `"42"`, which Rust's
// native `Hash`/`Eq` keep apart — the test tables pin `42 != "42"`).

import type { Directive } from "@dyn-rt/md-directive";
import { directive, extract } from "@dyn-rt/md-directive";
import type { Document, MarkdownParser } from "@dyn-rt/markdown";
import { parse as parseMarkdown, render as renderMarkdown } from "@dyn-rt/markdown";
import type { EntityMap, ExecuteRequest, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, EXEC, MSG, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError, toServerError } from "@dyn-rt/jupyter-server";
import { areEqual, asMap, kindOf, reflectRef, reflectTypeName, stableString } from "@dyn-rt/reflect";
import type { Uri } from "@dyn-rt/uri";
import { parse, pathToUriString } from "@dyn-rt/uri";

import { KeyRouterError, toKeyRouterError } from "../error.ts";
import { findLookupDirective, injectDirective, isLookup, resolveLookup } from "./lookup.ts";
import type { LookupRegistry } from "./processor.ts";

/** The authority all of this kernel's op URIs live under. */
export const KERNEL_AUTHORITY = "key-router-kernel";

/** The lookup op: `dynrt://key-router-kernel/lookup`. */
export const LOOKUP_URI = "dynrt://key-router-kernel/lookup";

/** The default lookup processor type: exact hashmap full-comparison lookup. */
export const HASHMAP_PROCESSOR = "hashmap";

/**
 * The jsonpath lookup processor type: canonicalized path patterns with
 * lineage/score matching.
 */
export const JSONPATH_PROCESSOR = "jsonpath";

/**
 * The type (typeid) lookup processor type: keys are canonical type keys (see
 * [`typeKeyOf`]); exact match. Lets rules key on the TYPE of the value at a
 * path instead of the path itself.
 */
export const TYPE_PROCESSOR = "type";

/**
 * The kernelspec name of the md-uri-router-kernel (`dynrt`) the resolved cells
 * are routed back to. Kept local (the md-uri-router-kernel's
 * `KERNEL_SPEC_NAME`) so @dyn-rt/md-uri-router-kernel stays a dev/test-only
 * concern of this package, like in @dyn-rt/fn-kernel.
 */
export const ROUTER_SPEC_NAME = "dynrt";

/** The scalar type key of a scalar value (Rust's `reflect_type_name` for scalars: `bool`/`i64`/`f64`/`string`). */
function scalarTypeKey(value: unknown): string {
  switch (kindOf(value)) {
    case "boolean":
      return "bool";
    case "number":
      return Number.isInteger(value) ? "i64" : "f64";
    case "bigint":
      return "i64";
    case "string":
      return "string";
    default:
      return reflectTypeName(value);
  }
}

/**
 * The canonical type key of a value: the exact type name for scalars, structs
 * and opaque leaves (e.g. `"i64"`, `"string"`, a class's name), and the kind
 * name `"map"` / `"sequence"` for dynamic containers (so rules can target
 * "any map" / "any sequence"). Port of `type_key_of`.
 */
export function typeKeyOf(value: unknown): string {
  switch (reflectRef(value)) {
    case "Map":
      return "map";
    case "Sequence":
      return "sequence";
    case "Scalar":
      return scalarTypeKey(value);
    default:
      return reflectTypeName(value);
  }
}

/**
 * A hashable lookup key: any JSON-shaped value — compared by structural
 * equality (reflect's `areEqual`, so `42 != "42"` since a number is never
 * equal to a string) and hashed by a kind-discriminating canonical string
 * built on reflect's `stableString` (Rust's native `Hash`/`Eq` role; plain
 * `stableString` equality would conflate `42` and `"42"`).
 */
export class LookupKey {
  /** The wrapped value. */
  readonly value: unknown;

  private constructor(value: unknown) {
    this.value = value;
  }

  /** Wraps a native value as a key. */
  static new(value: unknown): LookupKey {
    return new LookupKey(value);
  }

  /**
   * Wraps a parsed (wire) value as a key, normalized to a native scalar.
   * Only Eq+Hash scalars qualify (bool / integer / string); floats are
   * rejected (f64 is not Eq/Hash, so it cannot follow hashmap rules), and so
   * are sequences/maps/structs.
   */
  static fromReflect(value: unknown): LookupKey {
    const typeName = reflectTypeName(value);
    if (typeof value === "boolean") {
      return new LookupKey(value);
    }
    if (typeof value === "number") {
      if (Number.isInteger(value)) {
        return new LookupKey(value);
      }
      throw KeyRouterError.registry(`lookup key type '${typeName}' is a float; floats are not Eq/Hash and cannot be hashmap keys`);
    }
    if (typeof value === "bigint") {
      return new LookupKey(value);
    }
    if (typeof value === "string") {
      return new LookupKey(value);
    }
    throw KeyRouterError.registry(`lookup key type '${typeName}' is not hashable (only Eq+Hash scalar keys: bool/i64/string)`);
  }

  /** A display form of the key (its stable string rendering) for errors. */
  stableString(): string {
    return stableString(this.value);
  }

  /**
   * The canonical form used as the central map's hash key: the value's kind
   * plus its stable string, so equal values hash alike and different-typed
   * values (`42` vs `"42"`) never collide.
   */
  canonical(): string {
    return `${kindOf(this.value)}:${stableString(this.value)}`;
  }

  /** Structural (type-sensitive) equality: `42 == 42`, but `42 != "42"`. */
  equals(other: LookupKey): boolean {
    return areEqual(this.value, other.value);
  }
}

/**
 * The directive a registered key points at: injected into the cell (as a new
 * un-stamped fence) when a lookup matches the key. Stored as parts (not a
 * fence string) so injection builds a clean AST node.
 */
export class ResolvedDirective {
  /** The code-block format token (body content type), e.g. `toml`. */
  readonly format: string;
  /** The absolute-URI tag of the resolved directive, e.g. `dynrt://fn-kernel/invoke`. */
  readonly uri: string;
  /** The fenced body (may be empty for a pure-URI directive). */
  readonly body: string;

  private constructor(format: string, uri: string, body: string) {
    this.format = format;
    this.uri = uri;
    this.body = body;
  }

  static new(format: string, uri: string, body: string): ResolvedDirective {
    return new ResolvedDirective(format, uri, body);
  }

  /** The fence info string: `<format> <uri>`. */
  info(): string {
    return `${this.format} ${this.uri}`;
  }

  /**
   * Builds the [`Directive`] this resolved entry injects as (pure-URI when
   * the body is empty). Throws `Payload` when the URI is not absolute.
   */
  toDirective(): Directive {
    let uri: Uri;
    try {
      const reference = parse(this.uri);
      if ("Absolute" in reference) {
        uri = reference.Absolute;
      } else {
        throw new Error("not absolute");
      }
    } catch {
      throw KeyRouterError.payload(`resolved directive uri is not absolute: ${this.uri}`);
    }
    const body = this.body.trim() === "" ? undefined : this.body;
    return directive(uri, this.format, body);
  }

  /** Renders this resolved entry as a fenced block (spaced form). */
  toFence(): string {
    return this.toDirective().toFence();
  }
}

/**
 * PORT: the back-channel to the `dynrt` router — resolved cells are sent back
 * to it through this port (the stamp chain is the loop guard). Implemented
 * by the md-uri-router-kernel's `ServerKernelRouter` over the server's kernel
 * manager (wired via `wireRouter`); kept structural here so
 * @dyn-rt/md-uri-router-kernel stays a dev/test-only concern.
 */
export interface KernelRouter {
  /** Forwards one original client `message` to the running kernel of spec `kernelName` and returns its reply. Throws `ServerError`. */
  route(kernelName: string, message: Message, ctx: ExecutionContext): Promise<KernelReply>;
}

/**
 * The shared router slot (Rust `Arc<Mutex<Option<Arc<dyn KernelRouter>>>>`):
 * a mutable box the provisioner wires once via `wireRouter`/`setRouter`, and
 * every launched kernel shares.
 */
export interface RouterSlot {
  current: KernelRouter | undefined;
}

/** A fresh, empty router slot. */
export function newRouterSlot(): RouterSlot {
  return { current: undefined };
}

/**
 * PORT (composite, ADR 0024): what it means to BE a key-router-kernel — a
 * MIDDLEWARE [`KernelBackend`] (ADR 0022: it resolves + injects + re-routes,
 * it never executes) bundling the [`LookupRegistry`] role port and the
 * [`KernelRouter`] back-channel, with the whole resolve flow as the free
 * function [`resolveCell`]. The default adapter is `DefaultKeyRouterKernel`.
 */
export interface KeyRouterKernel extends KernelBackend {
  /** The shared lookup registry. */
  registry(): LookupRegistry;

  /** The shared router slot (wired by the provisioner via `wireRouter`). */
  routerSlot(): RouterSlot;

  /** The markdown parser used to re-render the cell after injection. */
  parser(): MarkdownParser;
}

/**
 * The resolve flow (the Rust default method `resolve_cell`, as a free
 * function): find the lookup directive, resolve its `key` via the registry +
 * named processor, inject the resolved directive as a new un-stamped fence,
 * re-render, and route the whole message back to `dynrt`. Resolution failures
 * come back as an in-band `error` broadcast + `status: "error"` reply (like a
 * leaf would produce).
 */
export async function resolveCell(kernel: KeyRouterKernel, request: Message, ctx: ExecutionContext): Promise<KernelReply> {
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

  let result: KernelReply;
  try {
    const set = extract(exec.code);
    const lookup = findLookupDirective(set);
    if (lookup === undefined) {
      throw KeyRouterError.lookupParse("no dynrt://key-router-kernel/lookup directive in cell");
    }
    if (!isLookup(lookup)) {
      throw KeyRouterError.lookupParse(`unknown op path ${pathToUriString(lookup.uri.path)} under dynrt://${KERNEL_AUTHORITY}/`);
    }
    const resolved = resolveLookup(lookup, kernel.registry());

    // inject the resolved directive after the lookup fence and re-render
    const root: Document = parseMarkdown(kernel.parser(), exec.code);
    injectDirective(root, lookup, resolved);
    const newCode = renderMarkdown(kernel.parser(), root);

    // forward the original message with the new code back to the router
    const forwarded: Message = {
      envelope: {
        ...request.envelope,
        content: { ...content, [EXEC.CODE]: newCode } satisfies EntityMap,
      },
      channel: request.channel,
    };
    const router = kernel.routerSlot().current;
    if (router === undefined) {
      throw KeyRouterError.noRouter();
    }
    try {
      result = await router.route(ROUTER_SPEC_NAME, forwarded, ctx);
    } catch (err) {
      throw KeyRouterError.adapter(err);
    }
  } catch (err) {
    const failure = toKeyRouterError(err);
    // in-band error outcome, like a leaf would produce
    const broadcasts: Message[] = [];
    if (!exec.silent) {
      broadcasts.push({
        envelope: replyEnvelope(request.envelope, MSG.ERROR, {
          ename: "KeyRouterError",
          evalue: failure.message,
          traceback: [] as string[],
        }),
        channel: Channel.Iopub,
      });
    }
    return {
      reply: {
        envelope: replyEnvelope(request.envelope, MSG.EXECUTE_REPLY, {
          status: "error",
          user_expressions: {} satisfies EntityMap,
        }),
        channel: Channel.Shell,
      },
      broadcasts,
    };
  }
  return result;
}
