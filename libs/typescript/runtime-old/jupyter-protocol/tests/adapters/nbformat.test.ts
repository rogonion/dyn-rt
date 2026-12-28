// Data-driven suite for the jupyter-protocol JSON ADAPTER (ADR 0004/0009),
// mirroring libs/rust/runtime/jupyter-protocol/tests/adapters/nbformat/serde_json.rs:
// src/adapters/nbformat/json.ts — the NotebookCodec port over shared
// real-world `.ipynb` fixtures from `libs/testdata/nbformat/`:
// fromJson -> validate -> toJson -> JSON-equal round trip, plus error cases
// (malformed JSON, non-object root, non-JSON shapes on the way out).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { areEqual, asSequence, scalarString } from "@dyn-rt/reflect";
import { JsonNotebookCodec, Notebook, nb, validateNotebook } from "../../src/index.ts";
import type { JupyterProtocolError } from "../../src/index.ts";
import { testdata } from "../common.ts";

interface CodecCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

function codec(): JsonNotebookCodec {
  return new JsonNotebookCodec();
}

/**
 * Round-trips a fixture file: fromJson -> validate -> toJson -> parse both
 * sides with JSON.parse and compare structurally. Returns "ok|<cells>".
 */
function roundtrip(file: string): string {
  const text = testdata(file);
  let notebook: Notebook;
  try {
    notebook = codec().fromJson(text);
  } catch (e) {
    return `from_json error: ${(e as JupyterProtocolError).message}`;
  }
  try {
    validateNotebook(notebook);
  } catch (e) {
    return `validate error: ${(e as JupyterProtocolError).message}`;
  }
  const cells = notebook.cellCount();
  let back: string;
  try {
    back = codec().toJson(notebook);
  } catch (e) {
    return `to_json error: ${(e as JupyterProtocolError).message}`;
  }
  const original: unknown = JSON.parse(text);
  const reencoded: unknown = JSON.parse(back);
  if (!areEqual(original, reencoded)) {
    return `roundtrip mismatch for ${file}`;
  }
  return `ok|${cells}`;
}

test("json_codec_cases", () => {
  const testData: CodecCase[] = [
    {
      run: () => roundtrip("minimal.ipynb"),
      expected: "ok|1",
      testTitle: "minimal.ipynb: fromJson -> validate -> toJson round trip",
    },
    {
      run: () => roundtrip("kitchen-sink.ipynb"),
      expected: "ok|3",
      testTitle: "kitchen-sink.ipynb: markdown+code(outputs)+raw cells round trip",
    },
    {
      run: () => {
        const notebook = codec().fromJson(testdata("kitchen-sink.ipynb"));
        const codeCellMap = notebook.cell(1);
        return `${scalarString(codeCellMap?.[nb.CELL_TYPE])}|${scalarString(codeCellMap?.[nb.CELL_ID])}`;
      },
      expected: "code|code-0002",
      testTitle: "parsed tree exposes cell type/id through the map accessors",
    },
    {
      run: () => {
        const notebook = codec().fromJson(testdata("kitchen-sink.ipynb"));
        const outputs = notebook.cell(1)?.[nb.OUTPUTS];
        const seq = asSequence(outputs);
        if (seq === undefined) return "outputs is not a sequence";
        const kinds: string[] = [];
        for (const output of seq) {
          const outputMap = output as Record<string, unknown>;
          kinds.push(String(scalarString(outputMap["output_type"])));
        }
        return kinds.join(",");
      },
      expected: "stream,execute_result,display_data,error",
      testTitle: "output entries keep their output_type order",
    },
    {
      run: () => {
        try {
          codec().fromJson("not json at all");
          return "unexpected ok";
        } catch (e) {
          return (e as JupyterProtocolError).message;
        }
      },
      // TS adaptation: the serde_json error text is replaced by the native
      // JSON.parse SyntaxError message (V8/Node).
      expected: "jupyter codec failed: invalid JSON: Unexpected token 'o', \"not json at all\" is not valid JSON",
      testTitle: "malformed JSON is a codec error",
    },
    {
      run: () => {
        try {
          codec().fromJson("[1, 2, 3]");
          return "unexpected ok";
        } catch (e) {
          return (e as JupyterProtocolError).message;
        }
      },
      expected: "jupyter codec failed: notebook JSON root is not an object",
      testTitle: "non-object JSON root is a codec error",
    },
    {
      run: () => {
        // TS adaptation: Rust's enum (Option::Some) has no runtime analogue in
        // TS; a bigint is a scalar JSON.stringify cannot represent, and the
        // adapter wraps the throw as a codec error just like serde_json's.
        const notebook = Notebook.fromMap({
          [nb.NBFORMAT]: 4,
          [nb.NBFORMAT_MINOR]: 5,
          [nb.CELLS]: [],
          bad: 1n,
        });
        try {
          codec().toJson(notebook);
          return "unexpected ok";
        } catch (e) {
          return (e as JupyterProtocolError).message;
        }
      },
      expected: "jupyter codec failed: serialization failed: Do not know how to serialize a BigInt",
      testTitle: "toJson rejects non-JSON shapes (bigint)",
    },
    {
      run: () => {
        // TS adaptation: JS object keys are always strings, so a numeric map
        // key is already the string "1" — JSON object keys stringify by
        // construction.
        const notebook = Notebook.fromMap({
          [nb.NBFORMAT]: 4,
          [nb.NBFORMAT_MINOR]: 5,
          [nb.CELLS]: [],
          bad: { 1: "one" },
        });
        const json = codec().toJson(notebook);
        const value = JSON.parse(json) as Record<string, Record<string, unknown>>;
        return JSON.stringify(value["bad"]?.["1"]);
      },
      expected: '"one"',
      testTitle: "toJson stringifies numeric map keys",
    },
    {
      run: () => {
        // TS adaptation: the Rust unit scalar crosses as JSON null, which in
        // TS is just `null`.
        const notebook = Notebook.fromMap({
          [nb.NBFORMAT]: 4,
          [nb.NBFORMAT_MINOR]: 5,
          [nb.CELLS]: [],
          nothing: null,
        });
        const json = codec().toJson(notebook);
        const value = JSON.parse(json) as Record<string, unknown>;
        return `${value["nothing"] === null}`;
      },
      expected: "true",
      testTitle: "null scalar serializes as JSON null",
    },
  ];
  const report = new TestReport("json_codec_cases", "jupyter-protocol JSON adapter: shared .ipynb fixtures round trip (src/adapters/nbformat/json.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
