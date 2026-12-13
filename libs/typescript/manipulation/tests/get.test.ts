// Data-driven suite for the `get` use case (ADR 0004/0009):
// tests src/application/get.ts — mirrors tests/application/get.rs of
// libs/rust/manipulation (go-json object.Get cases, ported to TS values).

import { test } from "vitest";
import { TestReport, newTestTitle, fixtures } from "@dyn-rt/test-support";
import { RegexPathTokenizer, parsePath, renderSegments } from "@dyn-rt/jsonpath";
import { get, ManipulationError, areEqual } from "../src/index.ts";

const tokenizer = new RegexPathTokenizer();
const getStr = (source: unknown, path: string) => get(source, parsePath(tokenizer, path));

interface GetCase {
  testTitle?: string;
  root: unknown;
  path: string;
  expected?: unknown[];
  expectError?: string;
}

const user = () => fixtures.sampleUser();
const complex = () => {
  const item = new fixtures.ComplexDataItem();
  item.Name = "item1";
  item.Value = 42;
  const data = new fixtures.ComplexData();
  data.ID = 1;
  data.Details = { env: "prod" };
  data.Items = [item];
  data.User = fixtures.sampleUser();
  return data;
};

const getCases: GetCase[] = [
  { testTitle: "nested map path", root: { store: { book: { title: "t" } } }, path: "$.store.book.title", expected: ["t"] },
  { testTitle: "struct field path (go case 1 equivalent)", root: user(), path: "$.Name", expected: ["amy"] },
  {
    testTitle: "recursive descent collects all Name fields (go case 2)",
    root: { Name: "root", child: { Name: "kid", grand: { Name: "leaf" } } },
    path: "$..Name",
    expected: ["root", "kid", "leaf"],
  },
  {
    testTitle: "union operator over class fields (go case 3)",
    root: user(),
    path: "$['Name','Email']",
    expected: ["amy", "amy@example.com"],
  },
  {
    testTitle: "union over map keys",
    root: { a: 1, b: 2, c: 3 },
    path: "$['a','c']",
    expected: [1, 3],
  },
  {
    testTitle: "slice then index then key (go case 4 equivalent)",
    root: { list: [{ v: "x" }, { v: "y" }, { v: "z" }] },
    path: "$.list[1].v",
    expected: ["y"],
  },
  { testTitle: "slice of sequence", root: [10, 20, 30, 40], path: "$[1:3]", expected: [20, 30] },
  { testTitle: "slice selector [1:5:2]", root: [0, 1, 2, 3, 4, 5, 6], path: "$[1:5:2]", expected: [1, 3] },
  { testTitle: "wildcard over sequence", root: [1, 2, 3], path: "$[*]", expected: [1, 2, 3] },
  { testTitle: "wildcard over map values", root: { a: 1, b: 2 }, path: "$.*", expected: [1, 2] },
  { testTitle: "union of indices", root: [10, 20, 30], path: "$[0,2]", expected: [10, 30] },
  { testTitle: "negative index counts from the end", root: [10, 20, 30], path: "$[-1]", expected: [30] },
  { testTitle: "missing map key yields no results (go case 5)", root: { a: 1 }, path: "$.nope", expected: [] },
  { testTitle: "get root object (go)", root: { a: 1 }, path: "$", expected: [{ a: 1 }] },
  { testTitle: "index out of bounds errors (go)", root: [1], path: "$[5]", expectError: "out of range" },
  { testTitle: "key on primitive errors (go)", root: 42, path: "$.a", expectError: "unsupported for kind scalar" },
  {
    testTitle: "recursive descent with slice then union (go case 6 equivalent)",
    root: { one: { Two: [10, 20, 30] } },
    path: "$.one..Two[0:2]",
    expected: [10, 20],
  },
  {
    testTitle: "descent into key then wildcard over sequence (go $.one..Two[*])",
    root: { one: { Two: [10, 20] } },
    path: "$.one..Two[*]",
    expected: [10, 20],
  },
  {
    testTitle: "complex nested class data (go ComplexData)",
    root: complex(),
    path: "$.Items[0].Value",
    expected: [42],
  },
  {
    testTitle: "descent into class fields",
    root: complex(),
    path: "$..Name",
    expected: ["item1", "amy"],
  },
];

test("get cases (src/application/get.ts)", () => {
  const report = new TestReport("get_cases", "get at a JSONPath over reflected values (src/application/get.ts)");
  for (const testCase of getCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    try {
      const got = getStr(testCase.root, testCase.path);
      if (testCase.expectError !== undefined) {
        report.failCase(`expected error containing ${testCase.expectError}, got ${JSON.stringify(got)}`);
      } else if (testCase.expected === undefined) {
        report.failCase("case needs an expectation");
      } else if (got.length !== testCase.expected.length || !got.every((g, i) => areEqual(g, testCase.expected![i]))) {
        report.failCase(`path ${testCase.path}: expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
      }
    } catch (err) {
      if (testCase.expectError !== undefined && err instanceof ManipulationError && err.message.includes(testCase.expectError)) {
        // expected
      } else {
        report.failCase(`path ${testCase.path}: unexpected error ${String(err)}`);
      }
    }
  }
  report.finish();
});

test("get renders matches stably", () => {
  const report = new TestReport("get_render_cases", "get results render via stableString (src/application/get.ts)");
  report.beginCase(newTestTitle("descent results render in traversal order"));
  const root = { b: { Name: "second" }, a: { Name: "first" } };
  const got = getStr(root, "$..Name").map((v) => `${v}`);
  // map iteration is insertion order: b before a
  if (got.join(",") !== "second,first") report.failCase(`got ${got.join(",")}`);
  report.finish();
});

export { renderSegments };
