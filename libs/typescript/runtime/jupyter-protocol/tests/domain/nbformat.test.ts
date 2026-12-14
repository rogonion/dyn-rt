// Data-driven suite for the jupyter-protocol domain, nbformat side
// (ADR 0004/0009), mirroring
// libs/rust/runtime/jupyter-protocol/tests/domain/nbformat.rs:
// src/domain/nbformat.ts — the Notebook (nbformat v4) accessors over a
// pure-JSON tree.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { asMap, asSequence, scalarString } from "@dyn-rt/reflect";
import { Notebook, nb } from "../../src/index.ts";
import { codeCell, sampleNotebook } from "../common.ts";

interface DomainCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("domain_nbformat_cases", () => {
  const testData: DomainCase[] = [
    {
      run: () => {
        const notebook = sampleNotebook();
        return `${notebook.nbformat()}|${notebook.nbformatMinor()}|${notebook.cellCount()}|${scalarString(notebook.cell(1)?.[nb.CELL_TYPE])}`;
      },
      expected: "4|5|2|code",
      testTitle: "Notebook accessors: nbformat/minor/cells/cell type",
    },
    {
      run: () => {
        const notebook = sampleNotebook();
        const kernelspec = asMap(asMap(notebook.metadata())?.["kernelspec"]);
        const name = scalarString(kernelspec?.["name"]);
        const firstCellId = scalarString(notebook.cell(0)?.[nb.CELL_ID]);
        return `${name}|${firstCellId}`;
      },
      expected: "dynrt|md-1",
      testTitle: "Notebook metadata + cell id traversal",
    },
    {
      run: () => {
        const empty = Notebook.fromMap({});
        return `${empty.nbformat() === undefined}|${empty.cellCount()}`;
      },
      expected: "true|0",
      testTitle: "empty Notebook: absent nbformat, zero cells",
    },
    {
      run: () => {
        const cell = codeCell("c-9", "src");
        return `${scalarString(cell[nb.CELL_ID])}|${cell[nb.OUTPUTS] !== undefined && asSequence(cell[nb.OUTPUTS]) !== undefined}`;
      },
      expected: "c-9|true",
      testTitle: "code cell map carries id and outputs",
    },
  ];
  const report = new TestReport("domain_nbformat_cases", "jupyter-protocol domain nbformat: Notebook accessors (src/domain/nbformat.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
