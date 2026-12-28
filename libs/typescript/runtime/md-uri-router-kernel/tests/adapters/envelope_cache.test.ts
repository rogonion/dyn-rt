// Data-driven suite for src/adapters/envelope_cache.ts (ADR 0004), mirroring
// libs/rust/runtime/md-uri-router-kernel/tests/adapters/envelope_cache.rs:
// the `dynrt.directives` envelope-metadata cache round-trip (write -> read),
// and absent/malformed behavior.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import type { EntityMap } from "@dyn-rt/jupyter-protocol";
import { scalarString } from "@dyn-rt/reflect";
import { debugStr, uriToUriString } from "@dyn-rt/uri";

import { cacheDirectives, cachedDirectives } from "../../src/adapters/envelope_cache.ts";
import { DIRECTIVES_CACHE_KEY } from "../../src/domain/kernel.ts";
import { codeCellOf, debugVec } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("envelope_cache_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const [, code] = codeCellOf("multi-directive.ipynb");
        const set = extract(code);
        const metadata: EntityMap = {};
        cacheDirectives(metadata, set);
        const raw = scalarString(metadata[DIRECTIVES_CACHE_KEY]);
        if (raw === undefined) throw new Error("cache key missing");
        const back = cachedDirectives(metadata);
        if (back === undefined) throw new Error("cache reads back");
        return `raw=${debugStr(raw)} len=${back.len()} uris=${debugVec([...back.iter()].map((d) => uriToUriString(d.uri)))}`;
      },
      expected:
        'raw="[{\\"uri\\":\\"dynrt://echo/run\\",\\"format\\":\\"toml\\",\\"body\\":\\"one\\"},{\\"uri\\":\\"dynrt://ast/inspect\\",\\"format\\":\\"json\\",\\"body\\":\\"{\\\\\\"two\\\\\\": 2}\\"}]" len=2 uris=["dynrt://echo/run", "dynrt://ast/inspect"]',
      testTitle: "write then read round-trips the parsed directives (JSON under dynrt.directives)",
    },
    {
      run: () => {
        const metadata: EntityMap = {};
        const back = cachedDirectives(metadata);
        return back === undefined ? "None" : `Some(${back.len()})`;
      },
      expected: "None",
      testTitle: "absent key -> None (callers parse the code themselves)",
    },
    {
      run: () => {
        const metadata: EntityMap = {};
        metadata[DIRECTIVES_CACHE_KEY] = "not json";
        const back = cachedDirectives(metadata);
        return back === undefined ? "None" : `Some(${back.len()})`;
      },
      expected: "None",
      testTitle: "malformed JSON -> None",
    },
  ];
  const report = new TestReport("envelope_cache_cases", "md-uri-router-kernel adapters: envelope directives cache round-trip (src/adapters/envelope_cache.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
