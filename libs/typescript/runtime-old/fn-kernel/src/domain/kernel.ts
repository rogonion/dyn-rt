// fn-kernel domain, kernel subdomain (ADR 0018/0019/0024): the op URIs the
// kernel answers to, the invoke model, and the ports — [`FnRegistry`] (the
// shared function registry role) and the composite [`FnKernel`] port that
// bundles it with the session [`FnContext`] and the kernel engine
// (`KernelBackend`), supplying the whole execute flow as a default method.
//
// The grammar is language-neutral at the DIRECTIVE level: a routed code cell
// carries fenced blocks tagged with absolute URIs under this kernel's
// authority — the same grammar and testdata a Rust fn-kernel port shares:
//
// - `dynrt://fn-kernel/invoke` — payload (toml primary, json/yaml secondary)
//   with `fn_name` + an `arguments` table of `{type: "value"|"invocation", ...}`.
// - `dynrt://fn-kernel/ctx/{get,set,delete,keys,reset}` — CRUD over the
//   shared session `FnContext`; payload is a table with `key` (and `value`
//   for set).
//
// TS adaptation: Rust traits become interfaces; the trait DEFAULT methods
// (`FnRegistry::merge`, `FnKernel::run_ctx_op` / `run_ctx_op_fields` /
// `execute_cell`) become free functions taking the port as first argument
// (`mergeInto`, `defaultRunCtxOp`, `defaultRunCtxOpFields`, `executeCell`) —
// any impl gets the composed behavior by delegating to them (ADR 0024, same
// pattern as jupyter-server's ports). `Arc<dyn FnRegistry>` collapses to the
// `FnRegistry` interface itself (TS objects are references). `Box<dyn
// Reflect>` collapses to `unknown`.

import type { Directive, Directives } from "@dyn-rt/md-directive";
import { extract } from "@dyn-rt/md-directive";
import type { EntityMap, Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, parseExecuteRequest, replyEnvelope } from "@dyn-rt/jupyter-protocol";
import type { ExecutionContext, KernelBackend, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { asMap, mapContainsKey, mapGet, reflectClone, scalarString } from "@dyn-rt/reflect";

import { errorMessage, FnKernelError, toFnKernelError } from "../error.ts";
import type { FnContext } from "./ctx.ts";
import { ctxOp, errorMsg, executeResultMsg, isInvokePath, opPath, parseInvoke, resolveInvoke, toNative } from "./invoke.ts";

/** The authority all of this kernel's op URIs live under. */
export const KERNEL_AUTHORITY = "fn-kernel";

/** The invoke op: `dynrt://fn-kernel/invoke`. */
export const INVOKE_URI = "dynrt://fn-kernel/invoke";

/** The ctx op prefix: `dynrt://fn-kernel/ctx/<op>`. */
export const CTX_URI_PREFIX = "dynrt://fn-kernel/ctx/";

/** The ctx ops: get / set / delete / keys / reset. */
export const CTX_OPS = ["get", "set", "delete", "keys", "reset"] as const;

/** The argument table's `type = "value"` — a literal carried in the snippet. */
export const ARG_TYPE_VALUE = "value";

/** The argument table's `type = "invocation"` — the native value is produced by calling another registered fn (`fn_name` + nested `arguments`). */
export const ARG_TYPE_INVOCATION = "invocation";

/**
 * A parsed invoke payload: which registered function to call and the raw
 * `arguments` table (arg name -> {type, value/fn_name, arguments}), as a
 * reflect tree.
 */
export interface InvokeSpec {
  /** The registered function name (`fn_name`). */
  fnName: string;
  /** The raw `arguments` table, as a reflect tree. */
  arguments: unknown;
}

/**
 * A registered function: takes the resolved arguments (arg name -> native
 * reflect value) plus the shared session context, and returns a native
 * reflect value. Read-write on `ctx`. Throws `FnKernelError` on failure.
 */
export type RegisteredFn = (args: EntityMap, ctx: FnContext) => unknown;

/**
 * PORT: the shared function registry — `name -> RegisteredFn`. Override-able:
 * the kernel holds a `FnRegistry` and exposes it, so a different backing
 * store (in-memory is the default `DefaultFnRegistry`; a remote fn service
 * is another) plugs in without touching the kernel.
 */
export interface FnRegistry {
  /** Registers `fn` under `name`, replacing any existing entry. Returns true when an entry was replaced. */
  register(name: string, fn: RegisteredFn): boolean;

  /** Removes the function registered under `name`. Returns true when an entry existed. */
  remove(name: string): boolean;

  /** All entries as (name, fn) pairs — lets `merge` work across different registry implementations. */
  snapshot(): [string, RegisteredFn][];

  /** Merges `other` into this registry (other's entries win on name clashes). Returns the number of entries added/replaced. */
  merge(other: FnRegistry): number;

  /** Calls the function registered under `name` with `args` and the shared `ctx`. */
  call(name: string, args: EntityMap, ctx: FnContext): unknown;

  /** Whether a function is registered under `name`. */
  contains(name: string): boolean;

  /** The registered names (sorted). */
  names(): string[];

  /** Number of registered functions. */
  len(): number;

  /** Whether the registry is empty. */
  isEmpty(): boolean;
}

/**
 * The Rust default method `FnRegistry::merge` as a free function (interfaces
 * cannot carry default bodies in TS): merges `other` into `registry`.
 */
export function mergeInto(registry: FnRegistry, other: FnRegistry): number {
  const entries = other.snapshot();
  for (const [name, fn] of entries) {
    registry.register(name, fn);
  }
  return entries.length;
}

/**
 * Convenience: register a function on any registry. (Rust `register_fn`;
 * a generic method on the trait would keep it from being usable as an
 * interface, so it is a free function here too.)
 */
export function registerFn(registry: FnRegistry, name: string, fn: RegisteredFn): boolean {
  return registry.register(name, fn);
}

/**
 * PORT (composite, ADR 0024): what it means to BE a fn-kernel — an ENDPOINT
 * (leaf) [`KernelBackend`] (it executes, it never routes) that processes
 * every directive addressed to `dynrt://fn-kernel/*` in a routed code cell:
 * `/invoke` calls a registered fn, `/ctx/<op>` mutates/reads the shared
 * session context. The role port ([`FnRegistry`]) and the context stay
 * separate; this port bundles them with `KernelBackend`. The execute flow is
 * the free function [`executeCell`]; the ctx-op defaults are
 * [`defaultRunCtxOp`] / [`defaultRunCtxOpFields`]. The default adapter is
 * `DefaultFnKernel` (adapters/kernel/default.ts).
 */
export interface FnKernel extends KernelBackend {
  /** The shared function registry. */
  registry(): FnRegistry;

  /** The shared session context (read-write; also mutated via ctx directives). */
  ctx(): FnContext;

  /** Runs one ctx op (`get`/`set`/`delete`/`keys`/`reset`) from its directive payload, returning the value to broadcast. */
  runCtxOp(op: string, directive: Directive): unknown;

  /** The ctx op over already-extracted fields. */
  runCtxOpFields(op: string, key?: string, value?: unknown): unknown;
}

/**
 * The Rust default method `FnKernel::run_ctx_op`: runs one ctx op from its
 * directive payload, returning the value to broadcast.
 */
export function defaultRunCtxOp(kernel: FnKernel, op: string, directive: Directive): unknown {
  let payload: unknown;
  try {
    payload = directive.bodyReflect();
  } catch (err) {
    throw FnKernelError.ctxError(errorMessage(err));
  }
  if (payload === undefined) {
    // keys / reset need no payload; get/set/delete need `key`
    return defaultRunCtxOpFields(kernel, op, undefined, undefined);
  }
  const table = asMap(payload);
  if (table === undefined) {
    throw FnKernelError.ctxError("ctx payload is not a table");
  }
  const key = scalarString(mapGet(table, "key"));
  const value = mapContainsKey(table, "value") ? toNative(mapGet(table, "value")) : undefined;
  return defaultRunCtxOpFields(kernel, op, key, value);
}

/** The Rust default method `FnKernel::run_ctx_op_fields`: the ctx op over already-extracted fields. */
export function defaultRunCtxOpFields(kernel: FnKernel, op: string, key?: string, value?: unknown): unknown {
  const ctx = kernel.ctx();
  switch (op) {
    case "get": {
      if (key === undefined) {
        throw FnKernelError.ctxError("ctx/get lacks a string key");
      }
      const found = ctx.get(key);
      if (found === undefined) {
        throw FnKernelError.ctxError(`ctx has no key '${key}'`);
      }
      return found;
    }
    case "set": {
      if (key === undefined) {
        throw FnKernelError.ctxError("ctx/set lacks a string key");
      }
      if (value === undefined) {
        throw FnKernelError.ctxError(`ctx/set for '${key}' lacks a value`);
      }
      ctx.set(key, reflectClone(value));
      return value;
    }
    case "delete": {
      if (key === undefined) {
        throw FnKernelError.ctxError("ctx/delete lacks a string key");
      }
      return ctx.delete(key);
    }
    case "keys": {
      return ctx.keys();
    }
    case "reset": {
      ctx.reset();
      return "reset";
    }
    default:
      throw FnKernelError.ctxError(`unknown ctx op '${op}'`);
  }
}

/**
 * The execute flow (the composite port's default `execute_cell`, as a free
 * function): process EVERY directive addressed to this kernel in document
 * order (a cell can ctx/set then invoke in one execution), stopping at the
 * first error (stop_on_error semantics). Each op emits an `execute_result`
 * (or in-band `error`) iopub broadcast unless `silent`. `executionCount` is
 * the adapter's bookkeeping value embedded in broadcasts and the reply.
 */
export function executeCell(kernel: FnKernel, request: Message, _ctx: ExecutionContext, executionCount: number): KernelReply {
  const content = asMap(request.envelope.content);
  if (content === undefined) {
    throw ServerError.invalidRequest("execute_request content is not a map");
  }
  const exec = parseExecuteRequest(content);

  let set: Directives;
  try {
    set = extract(exec.code);
  } catch (err) {
    throw ServerError.kernel(errorMessage(err));
  }

  const count = executionCount;
  const broadcasts: Message[] = [];
  let status = "ok";
  let handled = 0;
  for (const directive of set.asSlice()) {
    const path = opPath(directive);
    if (path === undefined) {
      continue; // not addressed to us
    }
    let value: unknown;
    let failure: FnKernelError | undefined;
    try {
      if (isInvokePath(path)) {
        const spec = parseInvoke(directive);
        const [fnName, args] = resolveInvoke(spec, kernel.registry(), kernel.ctx());
        value = kernel.registry().call(fnName, args, kernel.ctx());
      } else {
        const op = ctxOp(path);
        if (op !== undefined) {
          value = kernel.runCtxOp(op, directive);
        } else {
          throw FnKernelError.invokeParse(`unknown op path ${path} under dynrt://${KERNEL_AUTHORITY}/`);
        }
      }
    } catch (err) {
      failure = toFnKernelError(err);
    }
    handled += 1;
    if (failure !== undefined) {
      status = "error";
      if (!exec.silent) {
        broadcasts.push(errorMsg(request, failure));
      }
      break;
    }
    if (!exec.silent) {
      broadcasts.push(executeResultMsg(request, count, value));
    }
  }
  if (handled === 0) {
    status = "error";
    const err = FnKernelError.invokeParse(`no dynrt://${KERNEL_AUTHORITY}/* directive in cell`);
    if (!exec.silent) {
      broadcasts.push(errorMsg(request, err));
    }
  }

  const reply: Message = {
    envelope: replyEnvelope(request.envelope, MSG.EXECUTE_REPLY, {
      status,
      execution_count: count,
      user_expressions: {},
    }),
    channel: Channel.Shell,
  };
  return { reply, broadcasts };
}
