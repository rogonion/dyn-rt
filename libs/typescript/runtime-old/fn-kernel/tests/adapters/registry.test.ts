// Data-driven suite for src/adapters/registry.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/adapters/registry.rs:
// DefaultFnRegistry register/call/remove/merge over the FnRegistry port.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { scalarNumber } from "@dyn-rt/reflect";

import { argI64, DefaultFnRegistry } from "../../src/adapters/registry.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { registerFn } from "../../src/domain/kernel.ts";
import type { FnKernelError } from "../../src/error.ts";
import { debugOptNum, errKind, registryWithBasics } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("registry_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const registry = registryWithBasics();
        const args = { a: 2, b: 3 };
        const ctx = FnContext.new();
        const result = registry.call("add", args, ctx);
        return `${debugOptNum(scalarNumber(result))}|${registry.names().join(",")}`;
      },
      expected: "Some(5)|add,double",
      testTitle: "register + call with native args returns native number result",
    },
    {
      run: () => {
        const registry = registryWithBasics();
        try {
          registry.call("nope", {}, FnContext.new());
          return "ok";
        } catch (err) {
          const fnErr = err as FnKernelError;
          return `${errKind(fnErr)}|${fnErr.message}`;
        }
      },
      expected: "UnknownFn|unknown fn: nope",
      testTitle: "calling an unknown fn -> UnknownFn",
    },
    {
      run: () => {
        const registry = registryWithBasics();
        const removed = registry.remove("double");
        const other = DefaultFnRegistry.new();
        registerFn(other, "mul", (args) => argI64(args, "a") * argI64(args, "b"));
        const merged = registry.merge(other);
        return `${removed}|${merged}|${registry.names().join(",")}`;
      },
      expected: "true|1|add,mul",
      testTitle: "remove + merge (other wins on clashes, count returned)",
    },
  ];
  const report = new TestReport("fn_registry_cases", "fn-kernel adapters: DefaultFnRegistry register/call/remove/merge over the FnRegistry port (src/adapters/registry.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
