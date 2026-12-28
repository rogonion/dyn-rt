// Data-driven suite for src/domain/ctx.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/domain/ctx.rs: FnContext
// CRUD/reset/shared store — the same methods back the ctx directives and the
// in-program surface.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { scalarNumber, scalarString } from "@dyn-rt/reflect";

import { DefaultFnRegistry } from "../../src/adapters/registry.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { registerFn } from "../../src/domain/kernel.ts";
import { debugOptNum, debugOptStr } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("ctx_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const ctx = FnContext.new();
        ctx.set("answer", 42);
        ctx.set("name", "dynrt");
        const shared = ctx.clone();
        shared.set("extra", true);
        const keys = ctx.keys().join(",");
        const got = scalarNumber(ctx.get("answer"));
        const del = ctx.delete("name");
        const after = ctx.keys().join(",");
        return `${keys}|${debugOptNum(got)}|${del}|${after}|${ctx.len()}`;
      },
      expected: "answer,extra,name|Some(42)|true|answer,extra|2",
      testTitle: "FnContext CRUD; clones share the same store",
    },
    {
      run: () => {
        const ctx = FnContext.new();
        ctx.set("a", 1);
        ctx.reset();
        return `${ctx.isEmpty()}|${ctx.keys().length}`;
      },
      expected: "true|0",
      testTitle: "reset clears the whole context",
    },
    {
      run: () => {
        // fns receive ctx read-write: a fn that stores into ctx
        const registry = DefaultFnRegistry.new();
        registerFn(registry, "stash", (_args, ctx) => {
          ctx.set("stashed", "yes");
          return "ok";
        });
        const ctx = FnContext.new();
        registry.call("stash", {}, ctx);
        return debugOptStr(scalarString(ctx.get("stashed")));
      },
      expected: 'Some("yes")',
      testTitle: "registered fns can write to the shared ctx (read-write)",
    },
  ];
  const report = new TestReport("fn_ctx_cases", "fn-kernel domain: FnContext CRUD/reset/shared store (src/domain/ctx.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
