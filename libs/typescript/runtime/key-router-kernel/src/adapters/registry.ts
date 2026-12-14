// The DEFAULT [`LookupRegistry`] adapter (ADR 0023/0024), port of
// libs/rust/runtime/key-router-kernel/src/adapters/registry.rs: ONE central
// hashmap of `LookupKey -> (name, ResolvedDirective)` plus the registered
// [`LookupProcessor`]s — the "pointer table" mapping keys of any kind to the
// directive they resolve to.
//
// TS adaptation: Rust's `KeyRegistry` (&mut core) behind `Arc<Mutex<..>>` in
// the `DefaultLookupRegistry` handle collapses to ONE class per role — TS
// objects are references, so a `KeyRegistry` instance IS the shareable handle
// (the Rust tests' `Arc` clones are the same object here). `KeyRegistry` is
// the core with the built-in processors; `DefaultLookupRegistry` is the named
// default handle type.

import type { LookupKey, ResolvedDirective } from "../domain/kernel.ts";
import type { LookupProcessor, LookupRegistry } from "../domain/processor.ts";
import { RegistryEntries, RegisterMode } from "../domain/processor.ts";
import { KeyRouterError } from "../error.ts";
import { HashmapLookupProcessor, JsonpathLookupProcessor, TypeLookupProcessor } from "./processors.ts";

/**
 * The central registry: entries + processors. All mutations canonicalize
 * through the named processor first, then insert, then fire the change hooks
 * on every processor so each maintains its own index.
 */
export class KeyRegistry implements LookupRegistry {
  private readonly entriesValue = new RegistryEntries();
  private readonly byName = new Map<string, LookupKey>();
  /** Insertion order of names (names() follows it). */
  private readonly order: string[] = [];
  private readonly processors = new Map<string, LookupProcessor>();

  constructor() {
    this.addProcessor(new HashmapLookupProcessor());
    this.addProcessor(new JsonpathLookupProcessor());
    this.addProcessor(new TypeLookupProcessor());
  }

  static new(): KeyRegistry {
    return new KeyRegistry();
  }

  /**
   * Registers an additional lookup processor (available as a `type` in
   * lookup directives and `register` calls).
   */
  addProcessor(processor: LookupProcessor): void {
    this.processors.set(processor.processorType(), processor);
  }

  /** Whether a processor `type` is registered. */
  hasProcessor(processorType: string): boolean {
    return this.processors.has(processorType);
  }

  /** The registered processor types (sorted). */
  processorTypes(): string[] {
    return [...this.processors.keys()].sort();
  }

  /**
   * Registers `directive` under `name` + `key`, addressed by
   * `processorType`. The key is canonicalized by that processor first;
   * `mode` is then evaluated on the canonical key and the name.
   */
  register(processorType: string, name: string, key: LookupKey, directive: ResolvedDirective, mode: RegisterMode): void {
    const processor = this.processors.get(processorType);
    if (processor === undefined) {
      throw KeyRouterError.unknownProcessor(processorType);
    }
    const canonical = processor.canonicalize(key);
    if (mode === RegisterMode.FailIfExists && (this.entriesValue.has(canonical) || this.byName.has(name))) {
      throw KeyRouterError.registry(`key '${canonical.stableString()}' or name '${name}' already registered`);
    }
    this.entriesValue.set(canonical, name, directive);
    if (!this.byName.has(name)) {
      this.order.push(name);
    }
    this.byName.set(name, canonical);
    for (const hook of this.processors.values()) {
      hook.onRegistered(name, canonical);
    }
  }

  /** Removes the entry registered under `name`, firing `onRemoved` hooks. */
  remove(name: string): boolean {
    const key = this.byName.get(name);
    if (key === undefined) {
      return false;
    }
    this.byName.delete(name);
    const index = this.order.indexOf(name);
    if (index >= 0) {
      this.order.splice(index, 1);
    }
    this.entriesValue.delete(key);
    for (const hook of this.processors.values()) {
      hook.onRemoved(name, key);
    }
    return true;
  }

  /** The registered names, in insertion order. */
  names(): string[] {
    return this.order.filter((n) => this.byName.has(n));
  }

  /** Number of registered entries. */
  len(): number {
    return this.entriesValue.size;
  }

  /** Whether the registry is empty. */
  isEmpty(): boolean {
    return this.entriesValue.size === 0;
  }

  /** The central entries map (exposed for processors' `lookup`). */
  entries(): RegistryEntries {
    return this.entriesValue;
  }

  /**
   * Resolves `query` under `processorType` to the best-matching entry's
   * directive. `undefined` when nothing matches.
   */
  lookup(processorType: string, query: LookupKey): ResolvedDirective | undefined {
    const processor = this.processors.get(processorType);
    if (processor === undefined) {
      throw KeyRouterError.unknownProcessor(processorType);
    }
    for (const key of processor.lookup(query, this.entriesValue)) {
      const entry = this.entriesValue.get(key);
      if (entry !== undefined) {
        return entry.directive;
      }
    }
    return undefined;
  }

  // -- LookupRegistry port --

  registerProcessor(processor: LookupProcessor): void {
    this.addProcessor(processor);
  }
}

/**
 * The shared lookup registry handle — the DEFAULT [`LookupRegistry`] port
 * implementation. In TS a plain `KeyRegistry` instance is already shareable;
 * this named subclass is what the provisioner/kernel hold by default.
 */
export class DefaultLookupRegistry extends KeyRegistry {
  static override new(): DefaultLookupRegistry {
    return new DefaultLookupRegistry();
  }
}
