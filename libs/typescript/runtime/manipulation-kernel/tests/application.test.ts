// Data-driven suite for src/application.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/manipulation-kernel/tests/application.rs:
// registerManipulation — every manipulation.* fn over the shared .ipynb
// fixtures (libs/testdata/manipulation-kernel/), executed through
// DefaultFnKernel. Each fixture cell is self-contained (doc.set first).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { FnContext } from "@dyn-rt/fn-kernel";
import { FnKernelError } from "@dyn-rt/fn-kernel";
import type { FnRegistry } from "@dyn-rt/fn-kernel";

import { ALL_MANIPULATION_FNS, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET, FN_SET, registerManipulation } from "../src/index.ts";
import { codeCellOf, registryWithManipulation, runCell } from "./common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

test("register_manipulation_fixture_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => await runCell(codeCellOf("doc-set-get.ipynb")[1]),
      expected: "ok|1,{a:1,b:{c:2}}|",
      testTitle: "doc-set-get.ipynb: doc.set then doc.get round-trips the document",
    },
    {
      run: async () => await runCell(codeCellOf("get-paths.ipynb")[1]),
      expected: "ok|1,[a|b]|",
      testTitle: "get-paths.ipynb: get $.store.book[*].title returns all matches",
    },
    {
      run: async () => await runCell(codeCellOf("get-missing.ipynb")[1]),
      expected: "ok|1,[]|",
      testTitle: "get-missing.ipynb: get at a missing path returns an empty array",
    },
    {
      run: async () => await runCell(codeCellOf("set-create.ipynb")[1]),
      expected: "ok|1,1,{a:1,b:5}|",
      testTitle: "set-create.ipynb: set creates the missing $.b.c key, count 1",
    },
    {
      run: async () => await runCell(codeCellOf("set-invocation.ipynb")[1]),
      expected: "ok|1,1,{a:1,b:42}|",
      testTitle: "set-invocation.ipynb: set with an invocation value (answer -> 42) sets the native value",
    },
    {
      run: async () => await runCell(codeCellOf("delete.ipynb")[1]),
      expected: "ok|1,1,{b:2}|",
      testTitle: "delete.ipynb: delete $.a removes the key, count 1",
    },
    {
      run: async () => await runCell(codeCellOf("doc-reset.ipynb")[1]),
      expected: "ok|1,true,{}|",
      testTitle: "doc-reset.ipynb: doc.reset clears the document back to {}",
    },
    {
      run: async () => await runCell(codeCellOf("set-type-mismatch.ipynb")[1]),
      expected: "error|1|fn 'manipulation.set' failed: apply failed: shape mismatch in 'reflectApply': target 'number', source 'plain-object'",
      testTitle: "set-type-mismatch.ipynb: setting a map onto a number fails (ReflectApply, no conversion)",
    },
    {
      run: async () => await runCell(codeCellOf("get-json.ipynb")[1]),
      expected: "ok|1,[2]|",
      testTitle: "get-json.ipynb: json-format directives work the same (get $.a[1] -> 2)",
    },
    {
      run: async () => await runCell(codeCellOf("set-missing-key.ipynb")[1]),
      expected: "ok|1,1|",
      testTitle: "set-missing-key.ipynb: setting a missing map key creates it (TS maps carry no value-type info, so the entry gets a null default and is then set)",
    },
  ];
  const report = new TestReport("register_manipulation_fixture_cases", "manipulation-kernel application: registerManipulation fns over shared .ipynb fixtures (src/application.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("register_manipulation_direct_calls", async () => {
  const report = new TestReport(
    "register_manipulation_direct_calls",
    "manipulation-kernel application: registerManipulation on a DefaultFnRegistry — fns called directly via registry.call (src/application.ts)",
  );

  const registry: FnRegistry = registryWithManipulation();
  const ctx = FnContext.new();

  // all six fns registered (Rust lib.rs doctest)
  report.beginCase(newTestTitle("registerManipulation registers all six manipulation.* fns"));
  const names = registry.names();
  if (ALL_MANIPULATION_FNS.every((name) => names.includes(name)) && names.includes("answer")) {
    // pass
  } else {
    report.failCase(`names: ${JSON.stringify(names)}`);
  }

  // doc.get on a fresh ctx -> empty object
  report.beginCase(newTestTitle("doc.get with no document returns the empty object"));
  const empty = registry.call(FN_DOC_GET, {}, ctx);
  if (JSON.stringify(empty) !== "{}") report.failCase(`expected {}, got ${JSON.stringify(empty)}`);

  // doc.set stores the document, returns 1; doc.get round-trips
  report.beginCase(newTestTitle("doc.set then doc.get round-trips the document"));
  const one = registry.call(FN_DOC_SET, { value: { a: 1, b: { c: 2 } } }, ctx);
  const doc = registry.call(FN_DOC_GET, {}, ctx);
  if (one !== 1 || JSON.stringify(doc) !== JSON.stringify({ a: 1, b: { c: 2 } })) {
    report.failCase(`one=${JSON.stringify(one)} doc=${JSON.stringify(doc)}`);
  }

  // get at a path returns the matches array
  report.beginCase(newTestTitle("get $.a returns [1]"));
  const matches = registry.call(FN_GET, { path: "$.a" }, ctx);
  if (JSON.stringify(matches) !== "[1]") report.failCase(`got ${JSON.stringify(matches)}`);

  // set returns the count and persists into the ctx doc
  report.beginCase(newTestTitle("set $.b.c -> 1 and doc updated"));
  const count = registry.call(FN_SET, { path: "$.b.c", value: 5 }, ctx);
  const after = registry.call(FN_DOC_GET, {}, ctx);
  if (count !== 1 || JSON.stringify(after) !== JSON.stringify({ a: 1, b: { c: 5 } })) {
    report.failCase(`count=${count} doc=${JSON.stringify(after)}`);
  }

  // doc.reset returns true when a document was present, then doc.get is {}
  report.beginCase(newTestTitle("doc.reset -> true, then doc.get -> {}"));
  const had = registry.call(FN_DOC_RESET, {}, ctx);
  const cleared = registry.call(FN_DOC_GET, {}, ctx);
  if (had !== true || JSON.stringify(cleared) !== "{}") report.failCase(`had=${String(had)} cleared=${JSON.stringify(cleared)}`);

  // missing string arg -> ArgError with the verbatim message (wrapped as FnFailed by the registry's call, like Rust's DefaultFnRegistry)
  report.beginCase(newTestTitle("get without path -> FnFailed carrying ArgError 'argument 'path' is required and must be a string'"));
  try {
    registry.call(FN_GET, {}, ctx);
    report.failCase("expected an error");
  } catch (err) {
    if (
      err instanceof FnKernelError &&
      err.kind === "FnFailed" &&
      err.fnName === FN_GET &&
      err.message === "fn 'manipulation.get' failed: argument error: argument 'path' is required and must be a string"
    ) {
      // pass
    } else {
      report.failCase(`unexpected error ${String(err)}`);
    }
  }

  // missing value arg -> ArgError 'argument 'value' is required'
  report.beginCase(newTestTitle("doc.set without value -> FnFailed carrying ArgError 'argument 'value' is required'"));
  try {
    registry.call(FN_DOC_SET, {}, ctx);
    report.failCase("expected an error");
  } catch (err) {
    if (err instanceof FnKernelError && err.kind === "FnFailed" && err.fnName === FN_DOC_SET && err.message === "fn 'manipulation.doc.set' failed: argument error: argument 'value' is required") {
      // pass
    } else {
      report.failCase(`unexpected error ${String(err)}`);
    }
  }

  // manipulation failure maps to FnFailed with the fn name
  report.beginCase(newTestTitle("set a map onto a number -> FnFailed 'manipulation.set' carrying the manipulation error"));
  registry.call(FN_DOC_SET, { value: { a: 1 } }, ctx);
  try {
    registry.call(FN_SET, { path: "$.a", value: { x: 1 } }, ctx);
    report.failCase("expected FnFailed");
  } catch (err) {
    if (err instanceof FnKernelError && err.kind === "FnFailed" && err.fnName === FN_SET && err.message.startsWith("fn 'manipulation.set' failed: apply failed: ")) {
      // pass
    } else {
      report.failCase(`unexpected error ${String(err)}`);
    }
  }

  report.finish();
});
