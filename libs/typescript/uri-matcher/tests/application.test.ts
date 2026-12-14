// Data-driven suite for src/application.rs (ADR 0004/0009), mirroring
// libs/rust/uri-matcher/tests/application.rs. The cases live in the SHARED
// conformance table libs/testdata/uri-matcher/patterns.json (pattern +
// matches + rejects URI strings), loaded via @dyn-rt/test-support
// readTestdataJson so both language ports run the same table; this suite
// checks `matches` / `matchesStr` per case in one loop. Error cases are
// covered by tests/domain.test.ts and skipped here.

import { test } from "vitest";
import { TestReport, newTestTitle, readTestdataJson } from "@dyn-rt/test-support";
import { parse } from "@dyn-rt/uri";
import type { Uri } from "@dyn-rt/uri";
import { matches, matchesStr, parsePattern, toPatternString } from "../src/index.ts";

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

/** Parses a test URI string; must be an absolute URI. */
function absoluteUri(input: string): Uri {
  const ref = parse(input); // throws UriError if the test uri does not parse
  if ("Absolute" in ref) {
    return ref.Absolute;
  }
  throw new Error(`test uri must be absolute: ${JSON.stringify(input)}`);
}

test("shared pattern cases match (libs/testdata/uri-matcher/patterns.json)", () => {
  const report = new TestReport("shared_pattern_cases_match", "uri-matcher application: shared libs/testdata/uri-matcher/patterns.json — matches/matchesStr per case (src/application.ts)");
  for (const testCase of conformanceCases) {
    const title = testCase.title;
    const patternStr = testCase.pattern;
    if (testCase.error !== undefined) {
      continue; // covered by tests/domain.test.ts
    }
    let pattern;
    try {
      pattern = parsePattern(patternStr);
    } catch (err) {
      report.beginCase(newTestTitle(`${title} — pattern ${JSON.stringify(patternStr)}`));
      report.failCase(`pattern failed to parse: ${String(err)}`);
      continue;
    }
    const matchesList = testCase.matches ?? [];
    const rejectsList = testCase.rejects ?? [];
    for (const uriStr of [...matchesList, ...rejectsList]) {
      report.beginCase(newTestTitle(`${title} — pattern ${JSON.stringify(patternStr)} vs ${JSON.stringify(uriStr)}`));
      const uri = absoluteUri(uriStr);
      const shouldMatch = matchesList.includes(uriStr);
      const got = matches(pattern, uri);
      if (got !== shouldMatch) {
        report.failCase(`matches: expected ${shouldMatch}, got ${got} (pattern renders as ${JSON.stringify(toPatternString(pattern))})`);
      }
      // matchesStr agrees with parsePattern + matches
      const gotStr = matchesStr(patternStr, uri);
      if (gotStr !== shouldMatch) {
        report.failCase(`matchesStr: expected ${shouldMatch}, got ${gotStr}`);
      }
    }
  }
  report.finish();
});
