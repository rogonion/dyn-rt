// Data-driven suite over the shared `libs/testdata/js-eval-kernel/*.ipynb`
// fixtures (ADR 0004 tier 2 — TS-only consumers: Rust has no eval kernel,
// eval being a JS/TS-runtime concept): each fixture's code cells are executed
// through `DefaultJsEvalKernel` in order, and the typed-builder equivalent
// (EvalCell/EvalPayload) must produce the SAME outcome.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import type { KernelReply } from "@dyn-rt/jupyter-server";

import { EvalCell, EvalPayload } from "../../src/adapters/directives.ts";
import { DefaultJsEvalKernel } from "../../src/adapters/kernel/default.ts";
import { codeCellOf, codeCellsOf, errorText, executeRequestOf, replyStatus, resultJson, resultText, runCell } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Runs one cell through `kernel.handle`, returning `status|results|error`. */
async function runCellThrough(kernel: DefaultJsEvalKernel, code: string, cellId: string): Promise<string> {
  const reply: KernelReply = await kernel.handle(executeRequestOf(code), defaultExecutionContext());
  if (reply.reply === undefined) throw new Error("no reply");
  const status = replyStatus(reply.reply);
  if (status === undefined) throw new Error("no status");
  const results = reply.broadcasts
    .filter((m: Message) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
  const error = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .map((m) => errorText(m) ?? "")
    .find((text) => text !== "");
  return `${status}|${results.join(",")}|${error ?? ""}|${cellId}`;
}

/** Runs a fresh kernel over all code cells of `fixture`, in order. */
async function runFixture(fixture: string): Promise<string> {
  const kernel = DefaultJsEvalKernel.new();
  const out: string[] = [];
  for (const [id, code] of codeCellsOf(fixture)) out.push(await runCellThrough(kernel, code, id));
  return out.join(";");
}

test("fixture_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => await runFixture("run-basic.ipynb"),
      expected: "ok|42||cell-run-basic",
      testTitle: "run-basic.ipynb (js fence, 21 * 2) -> 42",
    },
    {
      run: async () => {
        // run-json.ipynb: object value -> text/plain stable string + application/json
        const kernel = DefaultJsEvalKernel.new();
        const [, code] = codeCellOf("run-json.ipynb");
        const reply = await kernel.handle(executeRequestOf(code), defaultExecutionContext());
        const result = reply.broadcasts.find((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT);
        if (result === undefined) throw new Error("no execute_result");
        return `${replyStatus(reply.reply ?? result)}|${resultText(result)}|${resultJson(result)}`;
      },
      expected: 'ok|{answer:42,tags:[a|b]}|{"answer":42,"tags":["a","b"]}',
      testTitle: "run-json.ipynb (object value) -> stable text + application/json",
    },
    {
      run: async () => await runFixture("run-error.ipynb"),
      expected: "error||eval error: kaput|cell-run-error",
      testTitle: "run-error.ipynb (throw) -> error broadcast, status error",
    },
    {
      run: async () => await runFixture("state-across-cells.ipynb"),
      expected: "ok|42||cell-state-set;ok|43||cell-state-read",
      testTitle: "state-across-cells.ipynb: var in cell 1 visible in cell 2 (js then mjs fence) -> 42, 43",
    },
    {
      run: async () => {
        // typed-builder equivalent of run-basic.ipynb produces the SAME outcome
        const [, fixtureCode] = codeCellOf("run-basic.ipynb");
        const kernel = DefaultJsEvalKernel.new();
        const fixtureOutcome = await runCellThrough(kernel, fixtureCode, "fixture");
        const kernel2 = DefaultJsEvalKernel.new();
        const typedCell = EvalCell.new().run("21 * 2").toMarkdown();
        const typedOutcome = await runCellThrough(kernel2, typedCell, "typed");
        const same = fixtureOutcome.split("|").slice(0, 3).join("|") === typedOutcome.split("|").slice(0, 3).join("|");
        return `${fixtureOutcome}|${typedOutcome}|${same}|${EvalPayload.fromCell(typedCell)?.source}`;
      },
      expected: "ok|42||fixture|ok|42||typed|true|21 * 2",
      testTitle: "fixture cell == typed EvalCell-built cell (run 21 * 2 -> 42)",
    },
    {
      run: async () => {
        // runCell builder matches the fixture's wire shape
        const [, fixtureCode] = codeCellOf("run-basic.ipynb");
        return `${runCell("21 * 2") === fixtureCode}`;
      },
      expected: "true",
      testTitle: "runCell() helper renders exactly the fixture's cell markdown",
    },
  ];
  const report = new TestReport(
    "js_eval_ipynb_fixture_cases",
    "js-eval-kernel adapters: shared .ipynb fixtures (libs/testdata/js-eval-kernel/ — TS-only, Rust has no eval kernel) executed through DefaultJsEvalKernel; typed-builder cells produce the same outcomes (src/adapters/kernel/default.ts + src/adapters/directives.ts)",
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
