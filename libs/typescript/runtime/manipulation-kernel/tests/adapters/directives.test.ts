// Data-driven suite for src/adapters/directives.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/manipulation-kernel/tests/adapters/directives.rs: typed
// ManipCell builders — round-trip (payload -> directive -> payload) and
// equivalence (a typed-built cell produces the SAME outcome as the shared
// .ipynb fixture cell).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { InvokePayload } from "@dyn-rt/fn-kernel";

import { ManipCell, manipPayloadOf } from "../../src/index.ts";
import { runCell } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Runs the cell built by `build` and summarizes like the fixture runner. */
async function runBuilt(build: () => ManipCell): Promise<string> {
  const cell = build();
  return await runCell(cell.toMarkdown());
}

test("directives_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        // round-trip: ManipCell -> markdown -> directives -> payloads
        const cell = ManipCell.new().docSet({ a: 1 }, "toml").get("$.a", "toml");
        const md = cell.toMarkdown();
        const directives = cell.asSlice();
        const names: string[] = [];
        for (const d of directives) {
          const [name] = manipPayloadOf(d);
          names.push(name);
        }
        // and the payload parses back to the same shape
        const payload = InvokePayload.fromDirective(directives[1]!);
        return `${names.join(",")}|${payload.fnName}|${md.includes("dynrt://fn-kernel/invoke")}`;
      },
      expected: "manipulation.doc.set,manipulation.get|manipulation.get|true",
      testTitle: "round-trip: docSet + get build markdown with invoke directives and parse back",
    },
    {
      run: async () =>
        await runBuilt(() =>
          ManipCell.new()
            .docSet({ a: 1, b: { c: 2 } }, "toml")
            .docGet("toml"),
        ),
      expected: "ok|1,{a:1,b:{c:2}}|",
      testTitle: "equivalence: typed docSet+docGet cell == doc-set-get.ipynb outcome",
    },
    {
      run: async () =>
        await runBuilt(() =>
          ManipCell.new()
            .docSet({ store: { book: [{ title: "a" }, { title: "b" }] } }, "toml")
            .get("$.store.book[*].title", "toml"),
        ),
      expected: "ok|1,[a|b]|",
      testTitle: "equivalence: typed docSet+get cell == get-paths.ipynb outcome",
    },
    {
      run: async () => await runBuilt(() => ManipCell.new().docSet({ a: 1, b: 0 }, "toml").set("$.b", 5, "toml").docGet("toml")),
      expected: "ok|1,1,{a:1,b:5}|",
      testTitle: "equivalence: typed docSet+set+docGet cell == set-create.ipynb outcome",
    },
    {
      run: async () => await runBuilt(() => ManipCell.new().docSet({ a: 1, b: 0 }, "toml").setInvocation("$.b", "answer", {}, "toml").docGet("toml")),
      expected: "ok|1,1,{a:1,b:42}|",
      testTitle: "equivalence: typed setInvocation cell == set-invocation.ipynb outcome",
    },
    {
      run: async () => await runBuilt(() => ManipCell.new().docSet({ a: 1, b: 2 }, "toml").delete("$.a", "toml").docGet("toml")),
      expected: "ok|1,1,{b:2}|",
      testTitle: "equivalence: typed delete cell == delete.ipynb outcome",
    },
    {
      run: async () =>
        await runBuilt(() =>
          ManipCell.new()
            .docSet({ a: [1, 2] }, "json")
            .get("$.a[1]", "json"),
        ),
      expected: "ok|1,[2]|",
      testTitle: "equivalence: typed json-format cell == get-json.ipynb outcome",
    },
    {
      run: async () => await runBuilt(() => ManipCell.new().docSet({ a: 1 }, "toml").docReset("toml").docGet("toml")),
      expected: "ok|1,true,{}|",
      testTitle: "equivalence: typed docReset cell == doc-reset.ipynb outcome",
    },
    {
      run: async () => await runBuilt(() => ManipCell.new().docSetInvocation("answer", {}, "toml").docGet("toml")),
      expected: "ok|1,42|",
      testTitle: "docSetInvocation: doc.set with value=invocation(answer) sets the native 42, doc.get returns it",
    },
  ];
  const report = new TestReport("directives_cases", "manipulation-kernel adapters/directives: typed ManipCell builders, round-trips + fixture equivalence (src/adapters/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
