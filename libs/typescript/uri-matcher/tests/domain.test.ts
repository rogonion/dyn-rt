// Data-driven suite for src/domain.ts (ADR 0004/0009), mirroring
// libs/rust/uri-matcher/tests/domain.rs. The cases live in the SHARED
// conformance table libs/testdata/uri-matcher/patterns.json (pattern string +
// canonical render + typed error variant), loaded via @dyn-rt/test-support
// readTestdataJson so both language ports run the same table; this suite
// checks parse_pattern / error variant / toPatternString / re-parse equality
// per case in one loop.

import { test } from "vitest";
import { TestReport, newTestTitle, readTestdataJson } from "@dyn-rt/test-support";
import { parsePattern, toPatternString, UriPatternError } from "../src/index.ts";
import type { UriPattern } from "../src/index.ts";

interface PatternCase {
  title: string;
  pattern: string;
  canonical?: string;
  matches?: string[];
  rejects?: string[];
  error?: string;
}

const conformanceDoc = readTestdataJson("uri-matcher", "patterns.json") as { suite: string; cases: PatternCase[] };
const conformanceCases = conformanceDoc.cases;

/** Structural equality of two pattern trees (plain object trees; key order is construction order). */
function patternEquals(a: UriPattern, b: UriPattern): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

test("shared pattern cases parse and render (libs/testdata/uri-matcher/patterns.json)", () => {
  const report = new TestReport(
    "shared_pattern_cases_parse_and_render",
    "uri-matcher domain: shared libs/testdata/uri-matcher/patterns.json — parsePattern / error variant / toPatternString / re-parse equality per case (src/domain.ts, src/application.ts::parsePattern)",
  );
  for (const testCase of conformanceCases) {
    const title = testCase.title;
    const patternStr = testCase.pattern;
    report.beginCase(newTestTitle(`${title} — pattern ${JSON.stringify(patternStr)}`));
    let tree: UriPattern;
    try {
      tree = parsePattern(patternStr);
    } catch (err) {
      if (testCase.error === undefined) {
        report.failCase(`expected parse success, but got ${String(err)}`);
      } else if (err instanceof UriPatternError && err.kind === testCase.error) {
        // expected typed error variant — pass
      } else {
        const gotKind = err instanceof UriPatternError ? err.kind : "other";
        report.failCase(`error variant: expected ${testCase.error}, got ${gotKind} (${String(err)})`);
      }
      continue;
    }
    if (testCase.error !== undefined) {
      report.failCase(`expected error ${testCase.error}, but pattern parsed to ${toPatternString(tree)}`);
      continue;
    }
    const canonical = testCase.canonical ?? patternStr;
    const rendered = toPatternString(tree);
    if (rendered !== canonical) {
      report.failCase(`toPatternString: expected ${JSON.stringify(canonical)}, got ${JSON.stringify(rendered)}`);
      continue;
    }
    // re-parsing the canonical render gives the same tree
    try {
      const again = parsePattern(rendered);
      if (!patternEquals(again, tree)) {
        report.failCase(`re-parse of canonical render gave a different tree: ${toPatternString(again)}`);
      }
    } catch (err) {
      report.failCase(`re-parse of canonical render ${JSON.stringify(rendered)} failed: ${String(err)}`);
    }
  }
  report.finish();
});
