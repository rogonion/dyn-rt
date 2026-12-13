// Data-driven suites for the `set` and `delete` use cases (ADR 0004/0009):
// tests src/application/set.ts + src/application/delete.ts — mirrors
// tests/application/set.rs and delete.rs of libs/rust/manipulation
// (go-json object.Set/Delete cases, ported to TS values).

import { test } from "vitest";
import { TestReport, newTestTitle, fixtures } from "@dyn-rt/test-support";
import { RegexPathTokenizer, parsePath } from "@dyn-rt/jsonpath";
import { set, deleteAt, ManipulationError, areEqual } from "../src/index.ts";

const tokenizer = new RegexPathTokenizer();
const setStr = (source: unknown, path: string, value: unknown) => set(source, parsePath(tokenizer, path), value);
const delStr = (source: unknown, path: string) => deleteAt(source, parsePath(tokenizer, path));

interface SetCase {
  testTitle?: string;
  root: () => unknown;
  path: string;
  value: unknown;
  expectedCount: number;
  expectedRoot: () => unknown;
  expectError?: string;
}

const setCases: SetCase[] = [
  {
    testTitle: "set existing map entry (go Set map entry)",
    root: () => ({ a: 1 }),
    path: "$.a",
    value: 99,
    expectedCount: 1,
    expectedRoot: () => ({ a: 99 }),
  },
  {
    testTitle: "set creates a missing map entry",
    root: () => ({ a: 1 }),
    path: "$.b",
    value: "new",
    expectedCount: 1,
    expectedRoot: () => ({ a: 1, b: "new" }),
  },
  {
    testTitle: "set sequence index replaces in place",
    root: () => [1, 2, 3],
    path: "$[1]",
    value: 20,
    expectedCount: 1,
    expectedRoot: () => [1, 20, 3],
  },
  {
    testTitle: "set at index == length appends",
    root: () => [1, 2],
    path: "$[2]",
    value: 3,
    expectedCount: 1,
    expectedRoot: () => [1, 2, 3],
  },
  {
    testTitle: "set past the end expands with defaults (go expansion)",
    root: () => [1, 2],
    path: "$[4]",
    value: 5,
    expectedCount: 1,
    expectedRoot: () => [1, 2, 0, 0, 5],
  },
  {
    testTitle: "set struct field directly (no conversion)",
    root: () => fixtures.sampleUser(),
    path: "$.Name",
    value: "bob",
    expectedCount: 1,
    expectedRoot: () => {
      const u = fixtures.sampleUser();
      u.Name = "bob";
      return u;
    },
  },
  {
    testTitle: "union set on map keys (go $.User['Name','Email'] equivalent)",
    root: () => ({ Name: "amy", Email: "a@x", ID: 1 }),
    path: "$['Name','Email']",
    value: "redacted",
    expectedCount: 2,
    expectedRoot: () => ({ Name: "redacted", Email: "redacted", ID: 1 }),
  },
  {
    testTitle: "slice selector sets every second element (go $[::2])",
    root: () => [0, 1, 2, 3, 4],
    path: "$[::2]",
    value: 9,
    expectedCount: 3,
    expectedRoot: () => [9, 1, 9, 3, 9],
  },
  {
    testTitle: "recursive descent set updates every Name (go $..Name)",
    root: () => ({ Name: "root", child: { Name: "kid" } }),
    path: "$..Name",
    value: "x",
    expectedCount: 2,
    expectedRoot: () => ({ Name: "x", child: { Name: "x" } }),
  },
  {
    testTitle: "set shape mismatch is a ReflectApply error",
    root: () => ({ a: 1 }),
    path: "$.a",
    value: "not-a-number",
    expectedCount: 0,
    expectedRoot: () => ({ a: 1 }),
    expectError: "apply failed",
  },
];

test("set cases (src/application/set.ts)", () => {
  const report = new TestReport("set_cases", "set at a JSONPath (src/application/set.ts)");
  for (const testCase of setCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const root = testCase.root();
    try {
      const count = setStr(root, testCase.path, testCase.value);
      if (testCase.expectError !== undefined) {
        report.failCase(`expected error containing ${testCase.expectError}, got count ${count}`);
      } else if (count !== testCase.expectedCount || !areEqual(root, testCase.expectedRoot())) {
        report.failCase(`expected count ${testCase.expectedCount} root ${JSON.stringify(testCase.expectedRoot())}, got count ${count} root ${JSON.stringify(root)}`);
      }
    } catch (err) {
      if (testCase.expectError !== undefined && err instanceof ManipulationError && err.message.includes(testCase.expectError)) {
        // expected
      } else {
        report.failCase(`unexpected error ${String(err)}`);
      }
    }
  }
  report.finish();
});

interface DeleteCase {
  testTitle?: string;
  root: () => unknown;
  path: string;
  expectedCount: number;
  expectedRoot: () => unknown;
  expectError?: string;
}

const deleteCases: DeleteCase[] = [
  {
    testTitle: "delete map entry (go $.address)",
    root: () => ({ name: "x", address: { city: "y" } }),
    path: "$.address",
    expectedCount: 1,
    expectedRoot: () => ({ name: "x" }),
  },
  {
    testTitle: "delete non-existent map key is a no-op (go)",
    root: () => ({ a: 1 }),
    path: "$.zzz",
    expectedCount: 0,
    expectedRoot: () => ({ a: 1 }),
  },
  {
    testTitle: "delete slice element shifts left (go $[1])",
    root: () => [1, 2, 3],
    path: "$[1]",
    expectedCount: 1,
    expectedRoot: () => [1, 3],
  },
  {
    testTitle: "delete index out of bounds errors (go)",
    root: () => [1],
    path: "$[9]",
    expectedCount: 0,
    expectedRoot: () => [1],
    expectError: "out of range",
  },
  {
    testTitle: "delete struct field resets it to zero (go)",
    root: () => fixtures.sampleUser(),
    path: "$.Name",
    expectedCount: 1,
    expectedRoot: () => {
      const u = fixtures.sampleUser();
      u.Name = "";
      return u;
    },
  },
  {
    testTitle: "union delete on map keys (go)",
    root: () => ({ a: 1, b: 2, c: 3 }),
    path: "$['a','c']",
    expectedCount: 2,
    expectedRoot: () => ({ b: 2 }),
  },
  {
    testTitle: "recursive descent delete removes every match (go $..City)",
    root: () => ({ City: "x", nested: { City: "y", deep: { City: "z" } } }),
    path: "$..City",
    expectedCount: 3,
    expectedRoot: () => ({ nested: { deep: {} } }),
  },
];

test("delete cases (src/application/delete.ts)", () => {
  const report = new TestReport("delete_cases", "delete at a JSONPath (src/application/delete.ts)");
  for (const testCase of deleteCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const root = testCase.root();
    try {
      const count = delStr(root, testCase.path);
      if (testCase.expectError !== undefined) {
        report.failCase(`expected error containing ${testCase.expectError}, got count ${count}`);
      } else if (count !== testCase.expectedCount || !areEqual(root, testCase.expectedRoot())) {
        report.failCase(`expected count ${testCase.expectedCount} root ${JSON.stringify(testCase.expectedRoot())}, got count ${count} root ${JSON.stringify(root)}`);
      }
    } catch (err) {
      if (testCase.expectError !== undefined && err instanceof ManipulationError && err.message.includes(testCase.expectError)) {
        // expected
      } else {
        report.failCase(`unexpected error ${String(err)}`);
      }
    }
  }
  report.finish();
});
