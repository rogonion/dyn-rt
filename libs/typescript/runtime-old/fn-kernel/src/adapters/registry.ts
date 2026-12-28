// The DEFAULT [`FnRegistry`] adapter (ADR 0024): an in-memory
// `Map<string, RegisteredFn>` registry. In TS the registered functions are
// JS functions — that is what makes this adapter the TS default; another
// backing store plugs into the same port.

import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import { scalarNumber } from "@dyn-rt/reflect";

import type { FnContext } from "../domain/ctx.ts";
import type { FnRegistry, RegisteredFn } from "../domain/kernel.ts";
import { mergeInto } from "../domain/kernel.ts";
import { errorMessage, FnKernelError } from "../error.ts";

/** The default in-memory function registry. */
export class DefaultFnRegistry implements FnRegistry {
  private readonly fns = new Map<string, RegisteredFn>();

  private constructor() {}

  /** An empty registry. */
  static new(): DefaultFnRegistry {
    return new DefaultFnRegistry();
  }

  register(name: string, fn: RegisteredFn): boolean {
    const replaced = this.fns.has(name);
    this.fns.set(name, fn);
    return replaced;
  }

  remove(name: string): boolean {
    return this.fns.delete(name);
  }

  snapshot(): [string, RegisteredFn][] {
    return [...this.fns.entries()];
  }

  merge(other: FnRegistry): number {
    return mergeInto(this, other);
  }

  call(name: string, args: EntityMap, ctx: FnContext): unknown {
    const fn = this.fns.get(name);
    if (fn === undefined) {
      throw FnKernelError.unknownFn(name);
    }
    try {
      return fn(args, ctx);
    } catch (err) {
      if (err instanceof FnKernelError && err.kind === "FnFailed") {
        throw err;
      }
      throw FnKernelError.fnFailed(name, errorMessage(err));
    }
  }

  contains(name: string): boolean {
    return this.fns.has(name);
  }

  names(): string[] {
    return [...this.fns.keys()].sort();
  }

  len(): number {
    return this.fns.size;
  }

  isEmpty(): boolean {
    return this.len() === 0;
  }
}

/** Helper for tests/examples: read an i64 arg (integer number), `0` when absent or not an integer. */
export function argI64(args: EntityMap, key: string): number {
  const value = scalarNumber(args[key]);
  return value !== undefined && Number.isInteger(value) ? value : 0;
}

/** Helper for tests/examples: a string value. */
export function strValue(s: string): unknown {
  return s;
}
