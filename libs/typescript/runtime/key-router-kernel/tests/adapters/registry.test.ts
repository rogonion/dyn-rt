// Data-driven suite for src/adapters/registry.rs (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/adapters/registry.rs:
// KeyRegistry/LookupRegistry — hashmap exact lookup (non-string keys too),
// jsonpath score matching + canonicalization collisions, register modes,
// processor hooks, custom processors.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";

import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, LookupKey, ResolvedDirective } from "../../src/domain/kernel.ts";
import type { LookupProcessor, LookupRegistry } from "../../src/domain/processor.ts";
import { isEmptyRegistry, RegisterMode, registerNew, RegistryEntries } from "../../src/domain/processor.ts";
import { KeyRouterError } from "../../src/error.ts";
import { DefaultLookupRegistry } from "../../src/adapters/registry.ts";
import { registryWithHashmapKey, registryWithJsonpathRef } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** A custom processor recording hook calls — proves the change hooks fire. */
class RecordingProcessor implements LookupProcessor {
  readonly registered: string[] = [];
  readonly removed: string[] = [];

  processorType(): string {
    return "recording";
  }
  canonicalize(key: LookupKey): LookupKey {
    return key;
  }
  onRegistered(name: string, key: LookupKey): void {
    this.registered.push(`${name}:${key.stableString()}`);
  }
  onRemoved(name: string, key: LookupKey): void {
    this.removed.push(`${name}:${key.stableString()}`);
  }
  lookup(query: LookupKey, entries: RegistryEntries): LookupKey[] {
    return entries.get(query) !== undefined ? [query] : [];
  }
}

test("registry_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const registry: LookupRegistry = DefaultLookupRegistry.new();
        return `${registry.processorTypes().join(",")}|${isEmptyRegistry(registry)}`;
      },
      expected: "hashmap,jsonpath,type|true",
      testTitle: "new registry ships the hashmap (default) + jsonpath + type processors",
    },
    {
      run: async () => {
        // hashmap processor: exact match on a NUMBER key
        const registry = registryWithHashmapKey();
        const hit = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new(42));
        const miss = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new(43));
        return `${hit !== undefined}|${miss === undefined}`;
      },
      expected: "true|true",
      testTitle: "hashmap lookup with a non-string key (42) hits; 43 misses",
    },
    {
      run: async () => {
        // 42 (number) and "42" (string) are different keys
        const registry = registryWithHashmapKey();
        const asString = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new("42"));
        return `${asString === undefined}`;
      },
      expected: "true",
      testTitle: 'Eq rules: number 42 != string "42"',
    },
    {
      run: async () => {
        // bool key
        const registry: LookupRegistry = DefaultLookupRegistry.new();
        registerNew(registry, HASHMAP_PROCESSOR, "flag", LookupKey.new(true), ResolvedDirective.new("toml", "dynrt://x/y", ""));
        const hit = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new(true));
        const miss = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new(false));
        return `${hit !== undefined}|${miss === undefined}`;
      },
      expected: "true|true",
      testTitle: "hashmap lookup with a bool key",
    },
    {
      run: async () => {
        // jsonpath processor: exact + wildcard score order
        const registry = registryWithJsonpathRef();
        registerNew(registry, JSONPATH_PROCESSOR, "wild", LookupKey.new("$.refs.*"), ResolvedDirective.new("toml", "dynrt://x/wild", ""));
        const best = registry.lookup(JSONPATH_PROCESSOR, LookupKey.new("$.refs.add"));
        const wild = registry.lookup(JSONPATH_PROCESSOR, LookupKey.new("$.refs.other"));
        return `${best!.uri}|${wild!.uri}`;
      },
      expected: "dynrt://fn-kernel/invoke|dynrt://x/wild",
      testTitle: "jsonpath: exact pattern beats wildcard for '$.refs.add'; wildcard catches '$.refs.other'",
    },
    {
      run: async () => {
        // canonicalization: "$['refs']['add']" and "$.refs.add" collide
        const registry = registryWithJsonpathRef();
        let dupError = false;
        try {
          registry.register(JSONPATH_PROCESSOR, "add-ref-2", LookupKey.new("$['refs']['add']"), ResolvedDirective.new("toml", "dynrt://x/dup", ""), RegisterMode.FailIfExists);
        } catch {
          dupError = true;
        }
        return `${dupError}|${registry.len()}`;
      },
      expected: "true|1",
      testTitle: "jsonpath canonicalize makes \"$['refs']['add']\" collide with '$.refs.add' under FailIfExists",
    },
    {
      run: async () => {
        // Override replaces in place
        const registry = registryWithHashmapKey();
        registry.register(HASHMAP_PROCESSOR, "answer-ref", LookupKey.new(42), ResolvedDirective.new("toml", "dynrt://x/overridden", ""), RegisterMode.Override);
        const hit = registry.lookup(HASHMAP_PROCESSOR, LookupKey.new(42))!;
        return `${hit.uri}|${registry.names().join(",")}`;
      },
      expected: "dynrt://x/overridden|answer-ref",
      testTitle: "RegisterMode.Override replaces the directive, keeps the name",
    },
    {
      run: async () => {
        // unknown processor type
        const registry: LookupRegistry = DefaultLookupRegistry.new();
        let err = "";
        try {
          registerNew(registry, "nope", "x", LookupKey.new(1), ResolvedDirective.new("toml", "dynrt://x/y", ""));
        } catch (e) {
          err = e instanceof KeyRouterError ? e.message : String(e);
        }
        let lookupErr = "";
        try {
          registry.lookup("nope", LookupKey.new(1));
        } catch (e) {
          lookupErr = e instanceof KeyRouterError ? e.message : String(e);
        }
        return `${err}|${lookupErr}`;
      },
      expected: "unknown lookup processor type: 'nope'|unknown lookup processor type: 'nope'",
      testTitle: "unknown processor type -> UnknownProcessor on register and lookup",
    },
    {
      run: async () => {
        // jsonpath processor rejects non-string keys at canonicalize
        const registry: LookupRegistry = DefaultLookupRegistry.new();
        let err = "";
        try {
          registerNew(registry, JSONPATH_PROCESSOR, "num", LookupKey.new(42), ResolvedDirective.new("toml", "dynrt://x/y", ""));
        } catch (e) {
          err = e instanceof KeyRouterError ? e.message : String(e);
        }
        return `${err}`;
      },
      expected: "registry error: jsonpath processor keys must be strings, got '42'",
      testTitle: "jsonpath processor canonicalize rejects non-string keys",
    },
    {
      run: async () => {
        // custom processor + hooks fire on register/remove
        const registry: LookupRegistry = DefaultLookupRegistry.new();
        const recording = new RecordingProcessor();
        registry.registerProcessor(recording);
        registerNew(registry, "recording", "k", LookupKey.new("hello"), ResolvedDirective.new("toml", "dynrt://x/y", ""));
        registry.remove("k");
        return `${recording.registered.join(",")}|${recording.removed.join(",")}|${isEmptyRegistry(registry)}`;
      },
      expected: "k:hello|k:hello|true",
      testTitle: "custom processor registered; onRegistered/onRemoved hooks fire with the canonical key",
    },
    {
      run: async () => {
        // names in insertion order; the same instance shares the store
        const registry = registryWithJsonpathRef();
        registerNew(registry, HASHMAP_PROCESSOR, "extra", LookupKey.new("k"), ResolvedDirective.new("toml", "dynrt://x/e", ""));
        return `${registry.names().join(",")}|${registry.len()}`;
      },
      expected: "add-ref,extra|2",
      testTitle: "names() is insertion-ordered; the shared handle sees the same store",
    },
    {
      run: async () => {
        // fromReflect rejects non-hashable wire values (sequences)
        let prefix = false;
        try {
          LookupKey.fromReflect([1]);
        } catch (err) {
          prefix = err instanceof KeyRouterError && err.message.startsWith("registry error: lookup key type");
        }
        return `${prefix}`;
      },
      expected: "true",
      testTitle: "LookupKey.fromReflect rejects non-Eq/Hash wire values (a sequence)",
    },
    {
      run: async () => {
        // floats are rejected (f64 is not Eq/Hash)
        let contains = false;
        try {
          LookupKey.fromReflect(1.5);
        } catch (err) {
          contains = err instanceof KeyRouterError && err.message.includes("floats are not Eq/Hash");
        }
        return `${contains}`;
      },
      expected: "true",
      testTitle: "LookupKey.fromReflect rejects float keys",
    },
  ];
  const report = new TestReport("key_router_registry_cases", "key-router-kernel adapters: KeyRegistry/LookupRegistry + processors (src/adapters/registry.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
