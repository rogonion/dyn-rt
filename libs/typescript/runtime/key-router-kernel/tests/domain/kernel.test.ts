// Data-driven suite for src/domain/kernel.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/domain/kernel.rs: the op URI
// consts, the hashable LookupKey (Eq + canonical hash via reflect), and the
// ResolvedDirective model.
//
// TS adaptation: Rust's `hash_of(&a) == hash_of(&b)` (DefaultHasher over the
// native Hash impl) becomes `a.canonical() === b.canonical()` — the canonical
// string IS the hash key in TS.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";

import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, KERNEL_AUTHORITY, LOOKUP_URI, LookupKey, ResolvedDirective } from "../../src/domain/kernel.ts";
import { KeyRouterError } from "../../src/error.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

test("domain_kernel_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => `${KERNEL_AUTHORITY}|${LOOKUP_URI}|${HASHMAP_PROCESSOR}|${JSONPATH_PROCESSOR}`,
      expected: "key-router-kernel|dynrt://key-router-kernel/lookup|hashmap|jsonpath",
      testTitle: "op URI + processor type consts",
    },
    {
      run: async () => {
        const d = ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", 'fn_name = "add"\n');
        return `${d.format}|${d.uri}|${d.info()}|${d.body}`;
      },
      expected: 'toml|dynrt://fn-kernel/invoke|toml dynrt://fn-kernel/invoke|fn_name = "add"\n',
      testTitle: "ResolvedDirective::new keeps parts; info() is the fence info string",
    },
    {
      run: async () => {
        // LookupKey: value equality + canonical hash, any value kind
        const a = LookupKey.new(42);
        const b = LookupKey.new(42);
        const c = LookupKey.new(43);
        const t = LookupKey.new(true);
        const s = LookupKey.new("42");
        return `${a.equals(b)}|${a.equals(c)}|${a.canonical() === b.canonical()}|${a.equals(t)}|${a.equals(s)}`; // number 42 != string "42"
      },
      expected: "true|false|true|false|false",
      testTitle: 'LookupKey: Eq + canonical hash — 42 == 42, 42 != 43, 42 != true, 42 != "42"',
    },
    {
      run: async () => {
        // sequences are NOT hashable keys: fromReflect rejects them
        let prefix = false;
        try {
          LookupKey.fromReflect([1, "x"]);
        } catch (err) {
          prefix = err instanceof KeyRouterError && err.message.startsWith("registry error: lookup key type");
        }
        return `${prefix}`;
      },
      expected: "true",
      testTitle: "LookupKey.fromReflect rejects a sequence key (not Eq+Hash)",
    },
  ];
  const report = new TestReport("key_router_domain_kernel_cases", "key-router-kernel domain: op URIs + LookupKey + ResolvedDirective (src/domain/kernel.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
