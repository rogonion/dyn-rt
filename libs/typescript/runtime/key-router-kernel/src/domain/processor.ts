// The `LookupProcessor` port (ADR 0023), port of
// libs/rust/runtime/key-router-kernel/src/domain/processor.rs: how the
// central [`KeyRegistry`] map is addressed. The registry stores entries in
// ONE hashmap keyed by [`LookupKey`]; each processor decides (a) how a key is
// canonicalized before registration, (b) how it is matched at lookup time,
// and (c) gets change hooks so it can build and maintain its own index.
//
// TS adaptations: traits -> interfaces; `Box<dyn LookupProcessor>` collapses
// to the interface; `HashMap<LookupKey, (String, ResolvedDirective)>` becomes
// the [`RegistryEntries`] class (a `Map` keyed by the key's canonical string,
// with `get`/`set`/`has`/`delete` taking [`LookupKey`]s — Rust's `Hash`/`Eq`
// dispatch); Rust `Result` -> throw [`KeyRouterError`]; the trait default
// methods (`register_new`, `is_empty`) become the free functions
// [`registerNew`] / [`isEmptyRegistry`].

import type { LookupKey, ResolvedDirective } from "./kernel.ts";

/**
 * Registration mode for a new entry (evaluated AFTER processor
 * canonicalization, on the canonical key).
 */
export const RegisterMode = {
  /** Error when the canonical key or the name is already taken. */
  FailIfExists: "FailIfExists" as const,
  /** Replace the existing entry's directive in place (order preserved). */
  Override: "Override" as const,
} as const;

/** Registration mode for a new entry (the Rust enum as a const object + union). */
export type RegisterMode = (typeof RegisterMode)[keyof typeof RegisterMode];

/** One registered entry as seen by processors: `(name, canonical key)` plus the directive payload. */
export interface RegistryEntry {
  /** The canonical key the entry is stored under. */
  key: LookupKey;
  /** The registered name. */
  name: string;
  /** The directive payload the key resolves to. */
  directive: ResolvedDirective;
}

/**
 * The central entries map (Rust `HashMap<LookupKey, (String, ResolvedDirective)>`):
 * keyed by the key's canonical string; lookups take [`LookupKey`]s and dispatch
 * through `canonical()` (Rust's `Hash`/`Eq` on `LookupKey`).
 */
export class RegistryEntries {
  private readonly map = new Map<string, RegistryEntry>();

  /** The entry stored under `key` (canonical), if any. */
  get(key: LookupKey): RegistryEntry | undefined {
    return this.map.get(key.canonical());
  }

  /** Whether an entry is stored under `key` (canonical). */
  has(key: LookupKey): boolean {
    return this.map.has(key.canonical());
  }

  /** Stores `directive` under `name` + `key` (canonical), replacing any existing entry. */
  set(key: LookupKey, name: string, directive: ResolvedDirective): void {
    this.map.set(key.canonical(), { key, name, directive });
  }

  /** Removes the entry stored under `key` (canonical). Returns true when it existed. */
  delete(key: LookupKey): boolean {
    return this.map.delete(key.canonical());
  }

  /** Number of entries. */
  get size(): number {
    return this.map.size;
  }

  /** All entries, in insertion order. */
  values(): RegistryEntry[] {
    return [...this.map.values()];
  }
}

/**
 * PORT: the shared lookup registry — the "pointer table" mapping
 * [`LookupKey`]s of any kind to the [`ResolvedDirective`] they resolve to,
 * plus the registered [`LookupProcessor`]s. Override-able: the kernel holds a
 * `LookupRegistry` and exposes it; the default is `DefaultLookupRegistry`.
 * (Rust's `Arc` handle collapses to the interface itself — TS objects are
 * references, so the same instance is shared across kernel instances.)
 */
export interface LookupRegistry {
  /**
   * Registers `directive` under `name` + `key`, addressed by
   * `processorType`. The key is canonicalized by that processor first;
   * `mode` is then evaluated on the canonical key and the name.
   */
  register(processorType: string, name: string, key: LookupKey, directive: ResolvedDirective, mode: RegisterMode): void;

  /** Registers an additional lookup processor. */
  registerProcessor(processor: LookupProcessor): void;

  /** Removes the entry registered under `name`. Returns true when it existed. */
  remove(name: string): boolean;

  /** The registered names, in insertion order. */
  names(): string[];

  /** Number of registered entries. */
  len(): number;

  /** The registered processor types (sorted). */
  processorTypes(): string[];

  /** Whether a processor `type` is registered. */
  hasProcessor(processorType: string): boolean;

  /**
   * Resolves a lookup `query` under `processorType` to the best-matching
   * entry's directive. `undefined` when nothing matches.
   */
  lookup(processorType: string, query: LookupKey): ResolvedDirective | undefined;
}

/** The Rust default method `LookupRegistry::register_new` as a free function: register with `RegisterMode.FailIfExists`. */
export function registerNew(registry: LookupRegistry, processorType: string, name: string, key: LookupKey, directive: ResolvedDirective): void {
  registry.register(processorType, name, key, directive, RegisterMode.FailIfExists);
}

/** The Rust default method `LookupRegistry::is_empty` as a free function. */
export function isEmptyRegistry(registry: LookupRegistry): boolean {
  return registry.len() === 0;
}

/**
 * Port: a lookup processor for one key kind. Implementations live in
 * `adapters/processors.ts` (built-ins) or are registered by users via
 * [`LookupRegistry.registerProcessor`].
 */
export interface LookupProcessor {
  /**
   * The `type` string used in lookup directives and `register` calls
   * (e.g. `"hashmap"`, `"jsonpath"`).
   */
  processorType(): string;

  /**
   * Canonicalize `key` before it enters the central map. Throwing rejects
   * the registration (e.g. a non-path string for the jsonpath processor).
   * The canonical key is what duplicate detection and the central hashmap
   * use.
   */
  canonicalize(key: LookupKey): LookupKey;

  /**
   * Hook fired after an entry was centrally registered (canonical key).
   * Processors build/update their index here (e.g. jsonpath feeds its
   * lineage index).
   */
  onRegistered(name: string, key: LookupKey): void;

  /** Hook fired after an entry was centrally removed. */
  onRemoved(name: string, key: LookupKey): void;

  /**
   * Find the entries matching `query`, best first (entry keys, canonical).
   * `entries` is the central map (the default hashmap processor reads it
   * directly; indexed processors use their own index built via the hooks).
   */
  lookup(query: LookupKey, entries: RegistryEntries): LookupKey[];
}
