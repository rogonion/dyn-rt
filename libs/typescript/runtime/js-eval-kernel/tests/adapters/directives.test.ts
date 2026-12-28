// Data-driven suite for src/adapters/directives.ts (ADR 0004/0009): the typed
// directive builders — EvalPayload (run) toDirective/toFence/fromDirective/
// fromCell round-trips in the js/javascript/mjs fence formats (the body is raw
// JS source, not a serde payload), format validation, and EvalCell compose ->
// parse -> read back.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";

import { EvalCell, EvalPayload, isSpecFormat, runUri } from "../../src/adapters/directives.ts";
import { ourDirectives } from "../../src/domain/eval.ts";
import type { JsEvalKernelError } from "../../src/error.ts";
import { errKind, runCell } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Runs `fn`, returning the thrown JsEvalKernelError on throw. */
function catchErr(fn: () => unknown): JsEvalKernelError {
  try {
    fn();
  } catch (err) {
    return err as JsEvalKernelError;
  }
  throw new Error("expected an error");
}

test("typed_builder_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const payload = EvalPayload.run("21 * 2");
        const directive = payload.toDirective();
        return `${uriToUriString(directive.uri)}|${directive.format}|${directive.body}|${directive.hasBody()}`;
      },
      expected: "dynrt://js-eval/run|js|21 * 2|true",
      testTitle: "EvalPayload.run().toDirective() defaults to the js fence with the raw source body",
    },
    {
      run: async () => {
        // toFence -> extract -> fromCell round-trip, all three formats
        let ok = true;
        for (const format of ["js", "javascript", "mjs"]) {
          const payload = EvalPayload.run("1 + 1");
          const fence = payload.toFence(format);
          const back = EvalPayload.fromCell(fence);
          ok = ok && back !== undefined && back.source === "1 + 1" && fence.startsWith(`\`\`\`${format} dynrt://js-eval/run\n`);
        }
        return `${ok}`;
      },
      expected: "true",
      testTitle: "toFence -> fromCell round-trip in js / javascript / mjs formats",
    },
    {
      run: async () => {
        const fence = EvalPayload.run("a = 1;\na + 1").toFence("mjs");
        return `${fence.startsWith("```mjs dynrt://js-eval/run\n")}|${fence.trimEnd().endsWith("```")}|${fence.includes("a = 1;\na + 1")}`;
      },
      expected: "true|true|true",
      testTitle: "toFence renders the spaced fence form with the multi-line source intact",
    },
    {
      run: async () => {
        // fromDirective on a run directive returns the source; foreign directive throws Payload
        const d = extract(runCell("x = 5")).asSlice()[0]!;
        const back = EvalPayload.fromDirective(d);
        const foreign = extract("```js dynrt://other-kernel/run\n1\n```\n").asSlice()[0]!;
        const err = catchErr(() => EvalPayload.fromDirective(foreign));
        return `${back.source}|${errKind(err)}`;
      },
      expected: "x = 5|Payload",
      testTitle: "fromDirective reads the source back; foreign authority -> Payload error",
    },
    {
      run: async () => {
        // fromCell: undefined when the cell has no js-eval directive
        const none = EvalPayload.fromCell("plain code, no fence\n");
        const found = EvalPayload.fromCell(runCell("2 ** 10"));
        return `${none === undefined}|${found?.source}`;
      },
      expected: "true|2 ** 10",
      testTitle: "fromCell: undefined without a js-eval directive, source with one",
    },
    {
      run: async () => {
        // format validation: only js/javascript/mjs are spec formats
        const err = catchErr(() => EvalPayload.run("1").toDirective("toml"));
        return `${isSpecFormat("js")}|${isSpecFormat("javascript")}|${isSpecFormat("mjs")}|${isSpecFormat("toml")}|${errKind(err)}|${err.message.includes("js|javascript|mjs")}`;
      },
      expected: "true|true|true|false|Payload|true",
      testTitle: "toDirective rejects non-JS fence formats (Payload)",
    },
    {
      run: async () => {
        // EvalCell compose -> markdown -> parse -> ourDirectives
        const cellMd = EvalCell.new().run("1 + 1").run("2 + 2", "mjs").toMarkdown();
        const set = extract(cellMd);
        const ours = ourDirectives(set);
        return `${ours.length}|${ours.map((d) => d.format).join(",")}|${EvalPayload.fromDirective(ours[1]!).source}`;
      },
      expected: "2|js,mjs|2 + 2",
      testTitle: "EvalCell composes run directives (mixed formats); parse reads them back in order",
    },
    {
      run: async () => {
        // EvalCell len/isEmpty/asSlice + directive() passthrough
        const cell = EvalCell.new();
        const empty = `${cell.isEmpty()}|${cell.len()}|${cell.asSlice().length}`;
        const payload = EvalPayload.run("7 * 6");
        cell.run("1").directive(payload.toDirective("javascript"));
        return `${empty}|${cell.isEmpty()}|${cell.len()}|${uriToUriString(runUri())}`;
      },
      expected: "true|0|0|false|2|dynrt://js-eval/run",
      testTitle: "EvalCell len/isEmpty/asSlice/directive + runUri helper",
    },
  ];
  const report = new TestReport("js_eval_typed_directive_cases", "js-eval-kernel adapters: typed directive builders (src/adapters/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
