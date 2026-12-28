// fn-kernel domain, ctx: the shared session `FnContext` — a string-keyed
// store of native reflect values, shareable via `clone()` across any number
// of kernel instances. The same methods back the `dynrt://fn-kernel/ctx/*`
// directives — one implementation, two surfaces (in-program and
// directive-driven), both read-write.
//
// TS adaptation: Rust's `Arc<Mutex<EntityMap>>` collapses to a plain
// `Record` held by reference — TS objects are reference types, so `clone()`
// returns a wrapper over the SAME store, mirroring the Arc semantics (no
// Mutex needed: JS is single-threaded).

import { reflectClone, stableString } from "@dyn-rt/reflect";

/**
 * The shared session context: a string-keyed store of native reflect values.
 * `clone()` shares the same store, so all kernel instances built from the
 * same context see the same state.
 */
export class FnContext {
  private readonly store: Record<string, unknown>;

  private constructor(store: Record<string, unknown>) {
    this.store = store;
  }

  /** An empty context. */
  static new(): FnContext {
    return new FnContext({});
  }

  /** A context over the SAME store (Rust `Clone` / Arc semantics). */
  clone(): FnContext {
    return new FnContext(this.store);
  }

  /** The value stored under `key`, cloned. */
  get(key: string): unknown {
    if (!Object.hasOwn(this.store, key)) {
      return undefined;
    }
    return reflectClone(this.store[key]);
  }

  /** Stores `value` under `key`, replacing any existing entry. */
  set(key: string, value: unknown): void {
    this.store[key] = value;
  }

  /** Removes `key`. Returns true when an entry existed. */
  delete(key: string): boolean {
    if (!Object.hasOwn(this.store, key)) {
      return false;
    }
    delete this.store[key];
    return true;
  }

  /** All keys, sorted. */
  keys(): string[] {
    return Object.keys(this.store).sort();
  }

  /** Clears the whole context (in place, so shared clones see it too). */
  reset(): void {
    for (const key of Object.keys(this.store)) {
      delete this.store[key];
    }
  }

  /** Number of entries. */
  len(): number {
    return Object.keys(this.store).length;
  }

  /** Whether the context is empty. */
  isEmpty(): boolean {
    return this.len() === 0;
  }

  /** Rust `Debug` impl: a map of key -> stable-string value. */
  debugString(): string {
    const parts = Object.keys(this.store).map((key) => `${key}:${stableString(this.store[key])}`);
    return `{${parts.join(",")}}`;
  }
}
