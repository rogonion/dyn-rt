// Data-driven suite for src/domain/kernel.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/domain/kernel.rs: op URI consts.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";

import { ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, CTX_OPS, CTX_URI_PREFIX, INVOKE_URI, KERNEL_AUTHORITY } from "../../src/domain/kernel.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("domain_kernel_cases", () => {
  const testData: Case[] = [
    {
      run: () => `${INVOKE_URI}|${CTX_URI_PREFIX}|${CTX_OPS.join(",")}`,
      expected: "dynrt://fn-kernel/invoke|dynrt://fn-kernel/ctx/|get,set,delete,keys,reset",
      testTitle: "op URI constants: invoke + ctx prefix + ops",
    },
    {
      run: () => `${KERNEL_AUTHORITY}|${ARG_TYPE_VALUE}|${ARG_TYPE_INVOCATION}`,
      expected: "fn-kernel|value|invocation",
      testTitle: "authority + argument-type constants",
    },
  ];
  const report = new TestReport("fn_domain_kernel_cases", "fn-kernel domain: op URIs + arg-type consts (src/domain/kernel.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
