// fn-kernel domain, invoke (ADR 0018/0019): the directive GRAMMAR of
// `dynrt://fn-kernel/*` — discovery (`findOurDirective`, `opPath`,
// `isInvokePath`, `ctxOp`), payload parsing (`parseInvoke`, `parseSnippet`),
// and recursive argument resolution (`resolveArguments`, `resolveInvoke`,
// `toNative`): `type = "value"` takes the literal from the snippet,
// `type = "invocation"` calls another registered fn (nested `arguments`) for
// the native value. Also the iopub `execute_result` / `error` message
// builders the execute flow broadcasts.
//
// TS adaptation: `Box<dyn Reflect>` collapses to `unknown` (native JS values
// ARE the reflect values); `Result<T, FnKernelError>` -> throw
// `FnKernelError`; `Option<&Directive>` -> `Directive | undefined`.

import type { Directive, Directives } from "@dyn-rt/md-directive";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import { adapters as reflectAdapters, asMap, asSequence, mapContainsKey, mapGet, scalarString, stableString } from "@dyn-rt/reflect";
import { hostToUriString, pathToUriString } from "@dyn-rt/uri";

import { errorMessage, FnKernelError } from "../error.ts";
import type { FnContext } from "./ctx.ts";
import { ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, CTX_OPS, KERNEL_AUTHORITY } from "./kernel.ts";
import type { FnRegistry, InvokeSpec } from "./kernel.ts";

/** Whether a directive is addressed to this kernel (authority host `fn-kernel`). */
function ourAuthority(directive: Directive): boolean {
  return directive.uri.authority !== null && hostToUriString(directive.uri.authority.host) === KERNEL_AUTHORITY;
}

/** Finds the first directive addressed to this kernel (authority `fn-kernel`), if any. */
export function findOurDirective(set: Directives): Directive | undefined {
  return set.asSlice().find(ourAuthority);
}

/**
 * The op path of a directive addressed to this kernel (`/invoke`,
 * `/ctx/set`, …), or `undefined` when the authority does not match.
 */
export function opPath(directive: Directive): string | undefined {
  return ourAuthority(directive) ? pathToUriString(directive.uri.path) : undefined;
}

/** Whether `path` is the invoke op (`/invoke`). */
export function isInvokePath(path: string): boolean {
  return path === "/invoke";
}

/**
 * Whether `path` is a ctx op (`/ctx/<op>` with op in `CTX_OPS`); returns the
 * op name.
 */
export function ctxOp(path: string): string | undefined {
  const rest = path.startsWith("/ctx/") ? path.slice("/ctx/".length) : undefined;
  if (rest === undefined) {
    return undefined;
  }
  return CTX_OPS.find((op) => op === rest);
}

/**
 * Parses an invoke directive's payload into an [`InvokeSpec`]: requires a
 * string `fn_name` and, when present, an `arguments` table.
 */
export function parseInvoke(directive: Directive): InvokeSpec {
  let tree: unknown;
  try {
    tree = directive.bodyReflect();
  } catch (err) {
    throw FnKernelError.invokeParse(errorMessage(err));
  }
  if (tree === undefined) {
    throw FnKernelError.invokeParse("invoke directive has no body");
  }
  const map = asMap(tree);
  if (map === undefined) {
    throw FnKernelError.invokeParse("invoke payload is not a table/map");
  }
  const fnName = scalarString(mapGet(map, "fn_name"));
  if (fnName === undefined) {
    throw FnKernelError.invokeParse("invoke payload lacks a string fn_name");
  }
  const args = mapContainsKey(map, "arguments") ? mapGet(map, "arguments") : {};
  return { fnName, arguments: args };
}

/**
 * Parses a snippet payload as its declared format into a reflect tree
 * (normalized cross-format tree) via reflect's deser helpers.
 */
export function parseSnippet(format: "json" | "yaml" | "toml", payload: string): unknown {
  try {
    return reflectAdapters.extensions.fromStrByFormat(payload, format, false);
  } catch (err) {
    throw FnKernelError.invokeParse(errorMessage(err));
  }
}

/**
 * Resolves an `arguments` table into concrete argument values: each entry is
 * a table with `type` — `value` clones the literal `value` subtree,
 * `invocation` recursively resolves the nested `arguments` and calls the
 * registered `fn_name`. Returns the args map passed to the fn.
 */
export function resolveArguments(argumentsValue: unknown, registry: FnRegistry, ctx: FnContext): EntityMap {
  const resolved: EntityMap = {};
  const map = asMap(argumentsValue);
  if (map === undefined) {
    throw FnKernelError.argError("arguments is not a table");
  }
  for (const [key, argTable] of Object.entries(map)) {
    // TS object keys are always strings, so the Rust "argument name is not a
    // string" branch cannot trigger here.
    const argName = key;
    const table = asMap(argTable);
    if (table === undefined) {
      throw FnKernelError.argError(`argument '${argName}' is not a table`);
    }
    const kind = scalarString(mapGet(table, "type"));
    if (kind === undefined) {
      throw FnKernelError.argError(`argument '${argName}' lacks a string type`);
    }
    if (kind === ARG_TYPE_VALUE) {
      if (!mapContainsKey(table, "value")) {
        throw FnKernelError.argError(`value argument '${argName}' lacks a value`);
      }
      // normalize the snippet's tree (toml/yaml/json parse output) into
      // native values, so fns read them with the scalar accessors
      resolved[argName] = toNative(mapGet(table, "value"));
    } else if (kind === ARG_TYPE_INVOCATION) {
      const fnName = scalarString(mapGet(table, "fn_name"));
      if (fnName === undefined) {
        throw FnKernelError.argError(`invocation argument '${argName}' lacks fn_name`);
      }
      const nested = mapContainsKey(table, "arguments") ? mapGet(table, "arguments") : {};
      const nestedArgs = resolveArguments(nested, registry, ctx);
      resolved[argName] = registry.call(fnName, nestedArgs, ctx);
    } else {
      throw FnKernelError.argError(`argument '${argName}' has unknown type '${kind}' (expected value|invocation)`);
    }
  }
  return resolved;
}

/**
 * Resolves an invoke spec's arguments against `registry`: the full execution
 * input `(fn_name, args)`, ready for `registry.call`.
 */
export function resolveInvoke(spec: InvokeSpec, registry: FnRegistry, ctx: FnContext): [string, EntityMap] {
  const args = resolveArguments(spec.arguments, registry, ctx);
  return [spec.fnName, args];
}

/**
 * Normalizes a parsed snippet tree (toml/yaml/json parse output) into native
 * values: scalars stay their native JS type, sequences become arrays, maps
 * become plain objects; anything else is kept as-is. This is what makes args
 * truly native in fns.
 */
export function toNative(value: unknown): unknown {
  // In Rust the numeric/bool checks come BEFORE string because
  // serde_json::Value's scalar_string stringifies numbers/bools too; native
  // TS values discriminate by typeof, so the order does not matter here.
  if (typeof value === "number" || typeof value === "boolean" || typeof value === "string") {
    return value;
  }
  const seq = asSequence(value);
  if (seq !== undefined) {
    return seq.map(toNative);
  }
  const map = asMap(value);
  if (map !== undefined) {
    const out: EntityMap = {};
    for (const [key, item] of Object.entries(map)) {
      out[key] = toNative(item);
    }
    return out;
  }
  return value;
}

/** Builds an iopub `execute_result` carrying the value's stable string. */
export function executeResultMsg(request: Message, count: number, value: unknown): Message {
  return {
    envelope: replyEnvelope(request.envelope, MSG.EXECUTE_RESULT, {
      execution_count: count,
      data: {
        "text/plain": stableString(value),
      },
      metadata: {},
    }),
    channel: Channel.Iopub,
  };
}

/** Builds an iopub `error` message for a failed op. */
export function errorMsg(request: Message, err: FnKernelError): Message {
  return {
    envelope: replyEnvelope(request.envelope, MSG.ERROR, {
      ename: "FnKernelError",
      evalue: err.message,
      traceback: [],
    }),
    channel: Channel.Iopub,
  };
}
