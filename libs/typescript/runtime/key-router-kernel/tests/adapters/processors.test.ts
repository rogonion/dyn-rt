// Data-driven suite for src/adapters/processors.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/adapters/processors.rs: the
// built-in LookupProcessor implementations — hashmap (identity canonicalize,
// exact lookup) and jsonpath (canonicalize via PathPattern, hook-fed index,
// score-ordered lookup), plus typeKeyOf.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";

import { LookupKey, ResolvedDirective, typeKeyOf } from "../../src/domain/kernel.ts";
import { RegistryEntries } from "../../src/domain/processor.ts";
import { KeyRouterError } from "../../src/error.ts";
import { HashmapLookupProcessor, JsonpathLookupProcessor, TypeLookupProcessor } from "../../src/adapters/processors.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** A one-entry central map (Rust `entries_with`). */
function entriesWith(key: LookupKey, name: string): RegistryEntries {
  const entries = new RegistryEntries();
  entries.set(key, name, ResolvedDirective.new("toml", "dynrt://x/y", ""));
  return entries;
}

test("processor_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const p = HashmapLookupProcessor.new();
        const key = LookupKey.new(7);
        const canon = p.canonicalize(key);
        const entries = entriesWith(canon, "seven");
        const hits = p.lookup(LookupKey.new(7), entries);
        const misses = p.lookup(LookupKey.new(8), entries);
        return `${p.processorType()}|${canon.equals(key)}|${hits.length}|${misses.length}`;
      },
      expected: "hashmap|true|1|0",
      testTitle: "hashmap: identity canonicalize; exact lookup hits only on full equality",
    },
    {
      run: async () => {
        const p = JsonpathLookupProcessor.new();
        // canonicalize: bracket form -> canonical dot form
        const canon = p.canonicalize(LookupKey.new("$['a']['b']"));
        return `${p.processorType()}|${canon.stableString()}`;
      },
      expected: "jsonpath|$.a.b",
      testTitle: "jsonpath canonicalize: \"$['a']['b']\" -> canonical '$.a.b'",
    },
    {
      run: async () => {
        // non-string key rejected
        const p = JsonpathLookupProcessor.new();
        try {
          p.canonicalize(LookupKey.new(1));
          return "ok";
        } catch (err) {
          return err instanceof KeyRouterError ? err.message : String(err);
        }
      },
      expected: "registry error: jsonpath processor keys must be strings, got '1'",
      testTitle: "jsonpath canonicalize rejects non-string keys",
    },
    {
      run: async () => {
        // index fed by hooks; lookup score-orders exact < wildcard
        const p = JsonpathLookupProcessor.new();
        const exact = p.canonicalize(LookupKey.new("$.a.b"));
        const wild = p.canonicalize(LookupKey.new("$.a.*"));
        p.onRegistered("exact", exact);
        p.onRegistered("wild", wild);
        const hits = p.lookup(LookupKey.new("$.a.b"), new RegistryEntries());
        const names = hits.map((k) => k.stableString());
        // remove hook updates the index
        p.onRemoved("exact", exact);
        const hits2 = p.lookup(LookupKey.new("$.a.b"), new RegistryEntries());
        return `${names.join(",")}|${hits2.length}`;
      },
      expected: "$.a.b,$.a.*|1",
      testTitle: "jsonpath: hooks feed the index; lookup returns exact before wildcard; onRemoved updates it",
    },
    {
      run: async () => {
        // invalid path rejected at canonicalize
        const p = JsonpathLookupProcessor.new();
        let prefix = false;
        try {
          p.canonicalize(LookupKey.new("not-a-path"));
        } catch (err) {
          prefix = err instanceof KeyRouterError && err.message.startsWith("registry error: invalid path:");
        }
        return `${prefix}`;
      },
      expected: "true",
      testTitle: "jsonpath canonicalize rejects invalid paths",
    },
    {
      run: async () => {
        const p = TypeLookupProcessor.new();
        const key = LookupKey.new("i64");
        const canon = p.canonicalize(key);
        const entries = entriesWith(canon, "i64-rule");
        const hits = p.lookup(LookupKey.new("i64"), entries);
        const misses = p.lookup(LookupKey.new("string"), entries);
        let numRejected = false;
        try {
          p.canonicalize(LookupKey.new(1));
        } catch {
          numRejected = true;
        }
        return `${p.processorType()}|${canon.equals(key)}|${hits.length}|${misses.length}|${numRejected}`;
      },
      expected: "type|true|1|0|true",
      testTitle: "type: identity canonicalize of string type keys; exact lookup; non-string keys rejected",
    },
    {
      run: async () => {
        // typeKeyOf: scalars by type name, containers by kind
        return `${typeKeyOf(42)}|${typeKeyOf("s")}|${typeKeyOf([1])}|${typeKeyOf({ a: 1 })}`;
      },
      expected: "i64|string|sequence|map",
      testTitle: "typeKeyOf: scalar type name; containers by kind (sequence/map)",
    },
  ];
  const report = new TestReport("key_router_processor_cases", "key-router-kernel adapters: built-in lookup processors (src/adapters/processors.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
