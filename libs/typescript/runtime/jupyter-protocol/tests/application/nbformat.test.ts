// Data-driven suite for the jupyter-protocol application, nbformat side
// (ADR 0004/0009), mirroring
// libs/rust/runtime/jupyter-protocol/tests/application/nbformat.rs:
// src/application/nbformat.ts — validateNotebook, over the sample notebook,
// the shared .ipynb fixtures, and invalid shapes (expected strings are the
// Rust Display messages verbatim).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec, Notebook, nb, validateNotebook } from "../../src/index.ts";
import type { JupyterProtocolError } from "../../src/index.ts";
import { codeCell, sampleNotebook, testdata } from "../common.ts";

interface AppCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

/** Rust `.map(|_| "ok").unwrap_or_else(|e| e.to_string())` — `message` is the Display string. */
function validateToString(notebook: Notebook): string {
  try {
    validateNotebook(notebook);
    return "ok";
  } catch (e) {
    return (e as JupyterProtocolError).message;
  }
}

test("application_nbformat_cases", () => {
  const codec = new JsonNotebookCodec();
  const testData: AppCase[] = [
    {
      run: () => validateToString(sampleNotebook()),
      expected: "ok",
      testTitle: "validate: sample notebook is valid nbformat v4",
    },
    {
      run: () => validateToString(codec.fromJson(testdata("minimal.ipynb"))),
      expected: "ok",
      testTitle: "validate: shared fixture minimal.ipynb is valid nbformat v4",
    },
    {
      run: () => validateToString(codec.fromJson(testdata("kitchen-sink.ipynb"))),
      expected: "ok",
      testTitle: "validate: shared fixture kitchen-sink.ipynb is valid nbformat v4",
    },
    {
      // rebuilt with nbformat 3
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 3,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [],
          }),
        ),
      expected: 'invalid notebook document: "nbformat" must be 4, got Some(3)',
      testTitle: "validate: nbformat != 4 rejected",
    },
    {
      run: () => validateToString(Notebook.fromMap({})),
      expected: 'invalid notebook document: "nbformat" must be 4, got None',
      testTitle: "validate: absent nbformat rejected (got None)",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 6,
            [nb.CELLS]: [],
          }),
        ),
      expected: 'invalid notebook document: "nbformat_minor" must be in 0..=5, got Some(6)',
      testTitle: "validate: nbformat_minor outside 0..=5 rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
          }),
        ),
      expected: 'invalid notebook document: missing "cells" sequence',
      testTitle: "validate: missing cells rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: "not an array",
          }),
        ),
      expected: 'invalid notebook document: "cells" is not a sequence',
      testTitle: "validate: non-sequence cells rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [42],
          }),
        ),
      expected: "invalid notebook document: cells[0] is not a map",
      testTitle: "validate: non-map cell rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [{ [nb.CELL_ID]: "x", [nb.METADATA]: {} }],
          }),
        ),
      expected: 'invalid notebook document: cells[0] is missing "cell_type"',
      testTitle: "validate: missing cell_type rejected",
    },
    {
      // unknown cell_type
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [{ [nb.CELL_ID]: "x", [nb.CELL_TYPE]: "video", [nb.METADATA]: {} }],
          }),
        ),
      expected: 'invalid notebook document: cells[0] has unknown cell_type "video"',
      testTitle: "validate: unknown cell_type rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [{ [nb.CELL_TYPE]: nb.MARKDOWN, [nb.METADATA]: {} }],
          }),
        ),
      expected: 'invalid notebook document: cells[0] is missing "id"',
      testTitle: "validate: missing cell id rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [{ [nb.CELL_ID]: "x", [nb.CELL_TYPE]: nb.MARKDOWN }],
          }),
        ),
      expected: 'invalid notebook document: cells[0] is missing "metadata"',
      testTitle: "validate: missing cell metadata rejected",
    },
    {
      // code cell without outputs
      run: () => {
        const noOutputs = codeCell("c-1", "x");
        delete noOutputs[nb.OUTPUTS];
        return validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [noOutputs],
          }),
        );
      },
      expected: 'invalid notebook document: code cells[0] is missing "outputs"',
      testTitle: "validate: code cell without outputs rejected",
    },
    {
      run: () =>
        validateToString(
          Notebook.fromMap({
            [nb.NBFORMAT]: 4,
            [nb.NBFORMAT_MINOR]: 5,
            [nb.CELLS]: [{ ...codeCell("c-1", "x"), [nb.OUTPUTS]: {} }],
          }),
        ),
      expected: 'invalid notebook document: code cells[0] "outputs" is not a sequence',
      testTitle: "validate: non-sequence outputs rejected",
    },
  ];
  const report = new TestReport("application_nbformat_cases", "jupyter-protocol application nbformat: validate_notebook (src/application/nbformat.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
