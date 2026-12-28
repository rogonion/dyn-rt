// Data-driven suite for src/domain/eval.ts + src/domain/kernel.ts (ADR
// 0004/0009): the `dynrt://js-eval/*` directive grammar (opPath / isRunPath /
// ourDirectives), the iopub message builders, and the executeCell execute
// flow over run directives — completion values, REPL-like global state across
// cells, errors, no-directive cells, the silent flag.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import { MSG } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import type { KernelReply } from "@dyn-rt/jupyter-server";
import { asMap, scalarString } from "@dyn-rt/reflect";

import { DefaultJsEvalKernel } from "../../src/adapters/kernel/default.ts";
import { isRunPath, KERNEL_AUTHORITY, ourDirectives, opPath, RUN_PATH, RUN_URI, SPEC_FORMATS } from "../../src/domain/eval.ts";
import { codeCellOf, errorName, errorText, executeRequestOf, executionCountOf, replyStatus, resultJson, resultText, runCell, runCell2 } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Runs one cell through `kernel.handle`, summarizing as `status|results|errors|count`. */
async function runCellThrough(kernel: DefaultJsEvalKernel, code: string, silent: boolean = false): Promise<string> {
  const reply: KernelReply = await kernel.handle(executeRequestOf(code, silent), defaultExecutionContext());
  if (reply.reply === undefined) throw new Error("no reply");
  const status = replyStatus(reply.reply);
  const count = executionCountOf(reply.reply);
  const results = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
  const errors = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .flatMap((m) => {
      const text = errorText(m);
      return text === undefined ? [] : [`ERR:${text}`];
    });
  return `${status}|${results.join(",")}|${errors.join(",")}|${count}`;
}

test("eval_grammar_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => `${KERNEL_AUTHORITY}|${RUN_URI}|${RUN_PATH}|${SPEC_FORMATS.join(",")}`,
      expected: "js-eval|dynrt://js-eval/run|run|js,javascript,mjs",
      testTitle: "op URI constants: authority + run uri + run path + spec formats",
    },
    {
      run: async () => {
        const set = extract(runCell("1 + 2"));
        const d = ourDirectives(set)[0];
        if (d === undefined) throw new Error("no our directive");
        const path = opPath(d);
        if (path === undefined) throw new Error("no op path");
        return `${path}|${isRunPath(path)}|${d.format}|${d.body}`;
      },
      expected: "/run|true|js|1 + 2",
      testTitle: "opPath + isRunPath on a run cell (format js, body is the raw source)",
    },
    {
      run: async () => {
        // foreign authority -> opPath undefined; unknown path is not the run path
        const foreign = extract("```js dynrt://other-kernel/run\n1\n```\n").asSlice()[0]!;
        const mixed = extract(`${runCell("1")}plain text\n\n\`\`\`js dynrt://other-kernel/x\n2\n\`\`\`\n\n${runCell("3", "mjs")}`);
        return `${opPath(foreign) === undefined}|${isRunPath("/other")}|${ourDirectives(mixed).length}|${ourDirectives(mixed)[1]?.format}`;
      },
      expected: "true|false|2|mjs",
      testTitle: "foreign directives are not ours; ourDirectives collects all dynrt://js-eval/* fences in order",
    },
  ];
  const report = new TestReport("js_eval_grammar_cases", "js-eval-kernel domain: op URI constants + directive grammar (src/domain/eval.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("execute_cell_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        return await runCellThrough(kernel, runCell("1 + 2"));
      },
      expected: "ok|3||1",
      testTitle: "executeCell: basic run returns the completion value -> execute_result 3, ok, count 1",
    },
    {
      run: async () => {
        // object value: text/plain = stable string, application/json present
        const kernel = DefaultJsEvalKernel.new();
        const reply = await kernel.handle(executeRequestOf(runCell("({ a: 1 })")), defaultExecutionContext());
        const result = reply.broadcasts.find((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT);
        if (result === undefined) throw new Error("no execute_result");
        return `${resultText(result)}|${resultJson(result)}`;
      },
      expected: '{a:1}|{"a":1}',
      testTitle: "executeResultMsg: text/plain stable string + application/json for a JSON-able value",
    },
    {
      run: async () => {
        // undefined completion value: no application/json (JSON.stringify -> undefined)
        const kernel = DefaultJsEvalKernel.new();
        const reply = await kernel.handle(executeRequestOf(runCell("undefined")), defaultExecutionContext());
        if (reply.reply === undefined) throw new Error("no reply");
        const result = reply.broadcasts.find((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT);
        if (result === undefined) throw new Error("no execute_result");
        const content = asMap(result.envelope.content);
        const data = content !== undefined ? asMap(content["data"]) : undefined;
        const hasJson = data !== undefined && Object.hasOwn(data, "application/json");
        return `${replyStatus(reply.reply)}|${hasJson}`;
      },
      expected: "ok|false",
      testTitle: "executeResultMsg: application/json omitted when JSON.stringify returns undefined",
    },
    {
      run: async () => {
        // global-scope bindings persist across two executions (indirect eval, REPL-like)
        const kernel = DefaultJsEvalKernel.new();
        const first = await runCellThrough(kernel, runCell("var jsEvalCounter = 40; jsEvalCounter + 2"));
        const second = await runCellThrough(kernel, runCell("jsEvalCounter + 3"));
        const onGlobal = (globalThis as Record<string, unknown>)["jsEvalCounter"];
        return `${first}|${second}|${onGlobal}`;
      },
      expected: "ok|42||1|ok|43||2|40",
      testTitle: "state persists across two executeCell calls: var in cell 1 is visible in cell 2 (global scope)",
    },
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        return await runCellThrough(kernel, runCell('throw new Error("boom")'));
      },
      expected: "error||ERR:eval error: boom|1",
      testTitle: "run that throws -> error broadcast (JsEvalError) + status error",
    },
    {
      run: async () => {
        // error broadcast carries ename JsEvalError and a non-empty traceback (the raw stack)
        const kernel = DefaultJsEvalKernel.new();
        const reply = await kernel.handle(executeRequestOf(runCell('throw new Error("kaput")')), defaultExecutionContext());
        const err = reply.broadcasts.find((m) => m.envelope.header.msgType === MSG.ERROR);
        if (err === undefined) throw new Error("no error broadcast");
        const content = asMap(err.envelope.content);
        const traceback = content !== undefined && Array.isArray(content["traceback"]) ? (content["traceback"] as unknown[]) : [];
        const stack = traceback.length > 0 ? scalarString(traceback[0]) : undefined;
        return `${errorName(err)}|${errorText(err)}|${stack !== undefined && stack.includes("kaput")}`;
      },
      expected: "JsEvalError|eval error: kaput|true",
      testTitle: "errorMsg: ename JsEvalError, evalue message, traceback [raw stack of the cause]",
    },
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        return await runCellThrough(kernel, "console.log('no directive here')\n");
      },
      expected: "error||ERR:no directive error: no dynrt://js-eval/* directive in cell|1",
      testTitle: "cell without a js-eval directive -> NoDirective error broadcast + status error",
    },
    {
      run: async () => {
        // silent=true suppresses broadcasts but still executes + replies
        const kernel = DefaultJsEvalKernel.new();
        const reply = await kernel.handle(executeRequestOf(runCell("6 * 7"), true), defaultExecutionContext());
        if (reply.reply === undefined) throw new Error("no reply");
        return `${replyStatus(reply.reply)}|${reply.broadcasts.length}`;
      },
      expected: "ok|0",
      testTitle: "silent execute: no broadcasts, still an ok execute_reply",
    },
    {
      run: async () => {
        // two run directives in one cell: both evaluated in order; stop at first error
        const kernel = DefaultJsEvalKernel.new();
        const both = await runCellThrough(kernel, runCell2("1 + 1", "2 + 2"));
        const kernel2 = DefaultJsEvalKernel.new();
        const stopOnError = await runCellThrough(kernel2, runCell2("1 + 1", 'throw new Error("stop")'));
        return `${both}|${stopOnError}`;
      },
      expected: "ok|2,4||1|error|2|ERR:eval error: stop|1",
      testTitle: "multi-directive cell: all runs execute in order; an error stops the cell (break)",
    },
    {
      run: async () => {
        // fixture cell through executeCell
        const [, code] = codeCellOf("run-basic.ipynb");
        const kernel = DefaultJsEvalKernel.new();
        return await runCellThrough(kernel, code);
      },
      expected: "ok|42||1",
      testTitle: "run-basic.ipynb fixture cell -> 42",
    },
  ];
  const report = new TestReport("js_eval_execute_cell_cases", "js-eval-kernel domain: executeCell execute flow over dynrt://js-eval/run directives (src/domain/kernel.ts + src/domain/eval.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
