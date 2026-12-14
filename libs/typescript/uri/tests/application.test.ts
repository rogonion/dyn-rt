// Data-driven suite for src/application.ts (ADR 0004/0009), mirroring
// libs/rust/uri/tests/application.rs. The URI-string cases live in the SHARED
// conformance table libs/testdata/uri/cases.json (input string + canonical
// render + parsed tree as tagged JSON + typed error), loaded via
// @dyn-rt/test-support readTestdataJson so both language ports run the same
// table; this suite checks parse / render / tree / error / round-trip per
// case in one loop. The percent-decode / query-pairs helper suites stay
// in-code (they are not URI documents).

import { test } from "vitest";
import { TestReport, newTestTitle, readTestdataJson } from "@dyn-rt/test-support";
import { parse, percentDecode, percentDecodeStr, queryPairs, render, UriError } from "../src/index.ts";

interface ConformanceCase {
  input: string;
  render?: string;
  tree?: unknown;
  error?: string;
}

const conformanceDoc = readTestdataJson("uri", "cases.json") as { suite: string; cases: ConformanceCase[] };
const conformanceCases = conformanceDoc.cases;

/** Structural deep equality (JSON-value semantics: key order irrelevant). */
function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) {
    return true;
  }
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) {
    return false;
  }
  if (Array.isArray(a) !== Array.isArray(b)) {
    return false;
  }
  const ka = Object.keys(a as Record<string, unknown>);
  const kb = Object.keys(b as Record<string, unknown>);
  if (ka.length !== kb.length) {
    return false;
  }
  const ra = a as Record<string, unknown>;
  const rb = b as Record<string, unknown>;
  return ka.every((k) => k in rb && deepEqual(ra[k], rb[k]));
}

/** JSON view of a parsed tree (classes -> plain objects, exactly what JSON.stringify emits). */
function treeJson(tree: unknown): unknown {
  return JSON.parse(JSON.stringify(tree));
}

test("shared conformance cases (libs/testdata/uri/cases.json)", () => {
  const report = new TestReport("shared_conformance_cases", "uri application: shared libs/testdata/uri/cases.json — parse/render/tree/error/round-trip per case (src/application.ts)");
  for (const testCase of conformanceCases) {
    const input = testCase.input;
    report.beginCase(newTestTitle(`case ${JSON.stringify(input)}`));
    if (testCase.error !== undefined) {
      // error case: parse must throw a UriError whose message contains the fragment
      let thrown: unknown;
      try {
        parse(input);
      } catch (err) {
        thrown = err;
      }
      if (!(thrown instanceof UriError)) {
        report.failCase(`expected UriError containing ${JSON.stringify(testCase.error)}, got ${String(thrown)}`);
      } else if (!thrown.message.includes(testCase.error)) {
        report.failCase(`error: expected message containing ${JSON.stringify(testCase.error)}, got ${JSON.stringify(thrown.message)}`);
      }
      continue;
    }
    const tree = parse(input);
    const rendered = render(tree);
    const problems: string[] = [];
    if (rendered !== testCase.render) {
      problems.push(`render: expected ${JSON.stringify(testCase.render)}, got ${JSON.stringify(rendered)}`);
    }
    if (!deepEqual(treeJson(tree), testCase.tree)) {
      problems.push(`tree: expected ${JSON.stringify(testCase.tree)}, got ${JSON.stringify(treeJson(tree))}`);
    }
    // round-trip: parse(render(tree)) must equal tree
    try {
      const again = parse(rendered);
      if (JSON.stringify(again) !== JSON.stringify(tree)) {
        problems.push(`round-trip: reparse gave ${render(again)}`);
      }
    } catch (err) {
      problems.push(`round-trip reparse failed: ${String(err)}`);
    }
    if (problems.length > 0) {
      report.failCase(problems.join("; "));
    }
  }
  report.finish();
});

interface HelperCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("percent_decode / percent_decode_str / query_pairs cases", () => {
  const testData: HelperCase[] = [
    {
      testTitle: "percent_decode: %20 space, %41 'A'",
      run: () => new TextDecoder().decode(percentDecode("a%20b%41")),
      expected: "a bA",
    },
    {
      testTitle: "percent_decode_str: %2f '/'",
      run: () => percentDecodeStr("%2f%2F"),
      expected: "//",
    },
    {
      testTitle: "percent_decode rejects bad pct",
      run: () => {
        try {
          percentDecode("a%2");
          return "";
        } catch (err) {
          return err instanceof UriError ? err.message : String(err);
        }
      },
      expected: 'invalid pct-encoded in percent-decode input: "a%2"',
    },
    {
      testTitle: "query_pairs: & split, first '=' split, pct-decoded, flag param has empty value",
      run: () => {
        const ref = parse("dynrt://h/p?op=run&empty=&flag&x=%41");
        if (!("Absolute" in ref)) throw new Error("expected absolute");
        const pairs = queryPairs(ref.Absolute);
        if (pairs === undefined) throw new Error("expected pairs");
        return pairs.map(([k, v]) => `${k}=${v}`).join(";");
      },
      expected: "op=run;empty=;flag=;x=A",
    },
    {
      testTitle: "query_pairs of a URI without query is undefined",
      run: () => {
        const ref = parse("dynrt://h/p");
        if (!("Absolute" in ref)) throw new Error("expected absolute");
        return String(queryPairs(ref.Absolute));
      },
      expected: "undefined",
    },
  ];
  const report = new TestReport("decode_and_query_cases", "uri application: percent_decode / percent_decode_str / query_pairs (src/application.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("render of parsed is idempotent over the shared table", () => {
  // render(parse(x)) twice must be a fixed point — over the shared table
  const report = new TestReport("render_of_parsed_is_idempotent", "uri application: render is idempotent on parsed trees, over the shared conformance table (src/application.ts)");
  for (const testCase of conformanceCases) {
    if (testCase.error !== undefined) {
      continue;
    }
    report.beginCase(newTestTitle(`idempotent ${JSON.stringify(testCase.input)}`));
    const once = render(parse(testCase.input));
    const twice = render(parse(once));
    if (once !== twice) {
      report.failCase(`expected idempotent, got ${JSON.stringify(once)} then ${JSON.stringify(twice)}`);
    }
  }
  report.finish();
});
