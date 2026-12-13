// Data-driven suite for the shared-testdata accessors (ADR 0004/0009):
// tests src/testdata.ts (repoRoot, testdataPath, readTestdata,
// readTestdataJson) against the canonical libs/testdata fixtures.

import { existsSync } from "node:fs";
import { test } from "vitest";
import { TestReport, newTestTitle } from "../src/index.ts";
import { repoRoot, testdataPath, readTestdata, readTestdataJson } from "../src/testdata.ts";

interface TestdataCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const testdataCases: TestdataCase[] = [
  {
    testTitle: "repoRoot points at the repository root",
    run: () => existsSync(`${repoRoot()}/libs/testdata`),
    expected: true,
  },
  {
    testTitle: "testdataPath resolves a markdown fixture",
    run: () => existsSync(testdataPath("markdown", "headings.md")),
    expected: true,
  },
  {
    testTitle: "readTestdata reads the fixture as text",
    run: () => readTestdata("markdown", "headings.md").startsWith("#"),
    expected: true,
  },
  {
    testTitle: "readTestdataJson parses a notebook fixture",
    run: () => (readTestdataJson("nbformat", "minimal.ipynb") as { nbformat: number }).nbformat,
    expected: 4,
  },
];

test("testdata accessor cases (src/testdata.ts)", () => {
  const report = new TestReport("testdata_cases", "shared libs/testdata accessors (src/testdata.ts)");
  for (const testCase of testdataCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
