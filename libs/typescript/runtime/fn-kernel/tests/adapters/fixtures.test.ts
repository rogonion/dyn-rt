// Data-driven suite over the shared `libs/testdata/fn-kernel/*.ipynb`
// fixtures (ADR 0004 tier 2), mirroring
// libs/rust/runtime/fn-kernel/tests/adapters/fixtures.rs: each fixture's
// code cell is executed through `DefaultFnKernel`, and the typed-builder
// equivalent (FnCell/InvokePayload) must produce the SAME outcome — the wire
// format (toml / json / yaml) and the construction path (raw fixture vs
// typed builders) work the same way.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { executeRequest, MSG } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";

import { CtxOp, CtxPayload, FnCell, InvokePayload } from "../../src/adapters/directives.ts";
import { DefaultFnKernel } from "../../src/adapters/kernel/default.ts";
import type { FnRegistry } from "../../src/domain/kernel.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { codeCellOf, errorText, registryWithCtxReader, replyStatus, resultText } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/**
 * Runs `code` through a fresh DefaultFnKernel sharing the basics+ctx-reader
 * registry, and summarizes the outcome as `status|result texts|error`.
 */
async function runCell(code: string): Promise<string> {
  const registry: FnRegistry = registryWithCtxReader();
  const kernel = DefaultFnKernel.new(registry, FnContext.new());
  const req = executeRequest(code, "cell-1", "s1", "tester");
  const reply = await kernel.handle(req, defaultExecutionContext());
  if (reply.reply === undefined) throw new Error("no reply");
  const status = replyStatus(reply.reply);
  if (status === undefined) throw new Error("no status");
  const results = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
  const error = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .map((m) => errorText(m) ?? "")
    .find((text) => text !== "");
  return `${status}|${results.join(",")}|${error ?? ""}`;
}

test("fixture_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const [, code] = codeCellOf("invoke-add.ipynb");
        return await runCell(code);
      },
      expected: "ok|5|",
      testTitle: "invoke-add.ipynb (toml, value args) -> 5",
    },
    {
      run: async () => {
        const [, code] = codeCellOf("invoke-nested.ipynb");
        return await runCell(code);
      },
      expected: "ok|44|",
      testTitle: "invoke-nested.ipynb (invocation arg double(21)) -> 44",
    },
    {
      run: async () => {
        // same invoke as invoke-add.ipynb but in json and yaml wire format
        const json = await runCell(codeCellOf("invoke-json.ipynb")[1]);
        const yaml = await runCell(codeCellOf("invoke-yaml.ipynb")[1]);
        return `${json}|${yaml}`;
      },
      expected: "ok|5||ok|5|",
      testTitle: "invoke-json.ipynb / invoke-yaml.ipynb: same invoke, other formats -> same 5",
    },
    {
      run: async () => {
        const [, code] = codeCellOf("ctx-ops.ipynb");
        return await runCell(code);
      },
      expected: "ok|40,40,[answer]|",
      testTitle: "ctx-ops.ipynb: ctx/set + invoke read_ctx + ctx/keys in one cell -> 40, 40, [answer]",
    },
    {
      run: async () => {
        const [, code] = codeCellOf("unknown-fn.ipynb");
        return await runCell(code);
      },
      expected: "error||unknown fn: nope",
      testTitle: "unknown-fn.ipynb -> error broadcast, status error",
    },
    {
      run: async () => {
        const [, code] = codeCellOf("bad-args.ipynb");
        const outcome = await runCell(code);
        // ArgError message mentions the unknown type
        return `${outcome.includes("unknown type 'mystery'")}`;
      },
      expected: "true",
      testTitle: "bad-args.ipynb -> ArgError (unknown argument type)",
    },
    {
      run: async () => {
        // typed-builder equivalent of invoke-add.ipynb produces the SAME outcome
        const [, fixtureCode] = codeCellOf("invoke-add.ipynb");
        const fixtureOutcome = await runCell(fixtureCode);
        const typedCell = FnCell.new().invoke(InvokePayload.new("add").argValue("a", 2).argValue("b", 3), "toml").toMarkdown();
        const typedOutcome = await runCell(typedCell);
        return `${fixtureOutcome}|${typedOutcome}|${fixtureOutcome === typedOutcome}`;
      },
      expected: "ok|5||ok|5||true",
      testTitle: "fixture cell == typed FnCell-built cell (invoke add 2+3 -> 5)",
    },
    {
      run: async () => {
        // typed-builder equivalent of ctx-ops.ipynb produces the SAME outcome
        const [, fixtureCode] = codeCellOf("ctx-ops.ipynb");
        const fixtureOutcome = await runCell(fixtureCode);
        const typedCell = FnCell.new().ctx(CtxOp.Set, CtxPayload.set("answer", 40), "toml").invoke(InvokePayload.new("read_ctx"), "toml").ctx(CtxOp.Keys, undefined, "toml").toMarkdown();
        const typedOutcome = await runCell(typedCell);
        return `${fixtureOutcome}|${typedOutcome}|${fixtureOutcome === typedOutcome}`;
      },
      expected: "ok|40,40,[answer]||ok|40,40,[answer]||true",
      testTitle: "fixture cell == typed FnCell-built cell (ctx/set + invoke + ctx/keys)",
    },
  ];
  const report = new TestReport(
    "fn_ipynb_fixture_cases",
    "fn-kernel adapters: shared .ipynb fixtures (libs/testdata/fn-kernel/) executed through DefaultFnKernel; typed-builder cells produce the same outcomes (src/adapters/kernel/default.ts + src/adapters/directives.ts)",
  );
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
