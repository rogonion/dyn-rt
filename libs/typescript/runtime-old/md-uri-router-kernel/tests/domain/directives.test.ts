// Data-driven suite for src/domain/directives.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/md-uri-router-kernel/tests/domain/directives.rs:
// extraction, stamp building/reading, first-un-stamped selection, AST stamp
// insertion + re-render, and stripStamps. Fixtures live in
// `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract, sameTarget } from "@dyn-rt/md-directive";
import { parseWith } from "@dyn-rt/markdown";
import { DirectiveCollector, Directives } from "@dyn-rt/md-directive";
import type { Uri } from "@dyn-rt/uri";
import { debugStr, parse, uriToUriString } from "@dyn-rt/uri";

import {
  allStamped,
  extractCell,
  firstUnstamped,
  insertStamp,
  renderCell,
  stampChains,
  stampDirective,
  stampTargets,
  stampedDirectives,
  stampedMatching,
  stripStamps,
  unstamped,
  unstampedMatching,
} from "../../src/domain/directives.ts";
import { STAMP_END_COMMENT, STAMP_START_COMMENT, stampUri } from "../../src/domain/kernel.ts";
import { codeCellOf, debugOption, debugVec, debugVecVec, parser } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

/** Parses a cell's code into a Directives set via extractCell. */
function cellOf(fixture: string): string {
  const [, code] = codeCellOf(fixture);
  const set = extractCell(parser(), code);
  return `len=${set.len()} uris=${debugVec([...set.iter()].map((d) => uriToUriString(d.uri)))} formats=${debugVec([...set.iter()].map((d) => d.format))}`;
}

/** Stamps the first un-stamped directive of a fixture's cell and re-renders it. */
function stampedRender(fixture: string, chain: string[]): string {
  const [, code] = codeCellOf(fixture);
  const p = parser();
  const collector = new DirectiveCollector();
  const root = parseWith(p, code, [collector]);
  const set = Directives.fromDirectives(collector.directives);
  const first = firstUnstamped(set);
  if (first === undefined) throw new Error("no first un-stamped directive");
  const stamp = stampDirective(chain, first.uri);
  insertStamp(root, first, stamp);
  return renderCell(p, root);
}

test("extraction_cases", () => {
  const testData: Case[] = [
    {
      run: () => cellOf("echo-by-uri.ipynb"),
      expected: 'len=1 uris=["dynrt://echo/run"] formats=["toml"]',
      testTitle: "fixture echo-by-uri: one toml directive at dynrt://echo/run",
    },
    {
      run: () => cellOf("plain.ipynb"),
      expected: "len=0 uris=[] formats=[]",
      testTitle: "fixture plain: no directives",
    },
    {
      run: () => cellOf("multi-directive.ipynb"),
      expected: 'len=2 uris=["dynrt://echo/run", "dynrt://ast/inspect"] formats=["toml", "json"]',
      testTitle: "fixture multi-directive: two directives in document order",
    },
    {
      run: () => {
        const [, code] = codeCellOf("echo-by-uri.ipynb");
        const set = extract(code);
        const d = [...set.iter()][0]!;
        return `has_body=${d.hasBody()} body=${debugOption(d.body)}`;
      },
      expected: 'has_body=true body=Some("payload = \\"hello echo\\"")',
      testTitle: "directive body is the fenced literal (trimmed)",
    },
  ];
  const report = new TestReport("extraction_cases", "md-uri-router-kernel domain: extract_cell over ipynb fixtures (src/domain/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("stamp_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const reference = parse("dynrt://echo/run");
        if (!("Absolute" in reference)) throw new Error("absolute");
        const target: Uri = reference.Absolute;
        const stamp = stampDirective(["inst-1", "inst-2"], target);
        const fence = stamp.toFence();
        // round-trip: the rendered fence parses back to the same stamp
        const set = extract(fence);
        const back = [...set.iter()][0]!;
        return `fence=${debugStr(fence.trim())} same_target=${sameTarget(back.uri, stampUri())} chain=${debugVecVec(stampChains(set))} target=${debugVec(stampTargets(set))}`;
      },
      expected: 'fence="```text dynrt://md-uri-router-kernel/proxied-by?chain=inst-1,inst-2&target=dynrt://echo/run\\n```" same_target=true chain=[["inst-1", "inst-2"]] target=["dynrt://echo/run"]',
      testTitle: "stamp_directive: pure-URI fence with chain + target query params, round-trips",
    },
    {
      run: () => {
        const rendered = stampedRender("multi-directive.ipynb", ["inst-1"]);
        const hasStart = rendered.includes(STAMP_START_COMMENT);
        const hasEnd = rendered.includes(STAMP_END_COMMENT);
        const stampUriText = "dynrt://md-uri-router-kernel/proxied-by?chain=inst-1&target=dynrt://echo/run";
        const hasStamp = rendered.includes(stampUriText);
        // order: start comment, echo fence, stamp, end comment, then the ast fence
        const iStart = rendered.indexOf(STAMP_START_COMMENT);
        const iEcho = rendered.indexOf("dynrt://echo/run\n");
        const iStamp = rendered.indexOf(stampUriText);
        const iEnd = rendered.indexOf(STAMP_END_COMMENT);
        const iAst = rendered.indexOf("dynrt://ast/inspect");
        const ordered = iStart < iEcho && iEcho < iStamp && iStamp < iEnd && iEnd < iAst;
        // the rest of the cell survives the re-render
        const keepsProse = rendered.includes("First echo, then ast:");
        return `start=${hasStart} end=${hasEnd} stamp=${hasStamp} ordered=${ordered} prose=${keepsProse}`;
      },
      expected: "start=true end=true stamp=true ordered=true prose=true",
      testTitle: "insert_stamp + render_cell: stamp right next to the first directive, boundary comments around, whole cell re-rendered",
    },
    {
      run: () => {
        const rendered = stampedRender("multi-directive.ipynb", ["inst-1"]);
        const set = extract(rendered);
        const first = firstUnstamped(set);
        const stamped = [...stampedDirectives(set)].map((s) => `${uriToUriString(s.directive.uri)}<-chain:${s.chain.join("+")}`);
        return `first_unstamped=${debugOption(first === undefined ? undefined : uriToUriString(first.uri))} all_stamped=${allStamped(set)} stamped=${debugVec(stamped)}`;
      },
      expected: 'first_unstamped=Some("dynrt://ast/inspect") all_stamped=false stamped=["dynrt://echo/run<-chain:inst-1"]',
      testTitle: "after stamping the first directive, first_unstamped hops to the next one",
    },
    {
      run: () => {
        // stamp both directives of multi-directive.ipynb -> all stamped
        let code = stampedRender("multi-directive.ipynb", ["inst-1"]);
        const p = parser();
        const collector = new DirectiveCollector();
        const root = parseWith(p, code, [collector]);
        const set = Directives.fromDirectives(collector.directives);
        const second = firstUnstamped(set);
        if (second === undefined) throw new Error("no second");
        const stamp = stampDirective(["inst-1", "inst-2"], second.uri);
        insertStamp(root, second, stamp);
        code = renderCell(p, root);
        const set2 = extract(code);
        return `all_stamped=${allStamped(set2)} unstamped=${[...unstamped(set2)].length} chains=${debugVecVec(stampChains(set2))}`;
      },
      expected: 'all_stamped=true unstamped=0 chains=[["inst-1"], ["inst-1", "inst-2"]]',
      testTitle: "stamping every directive leaves nothing to route (all_stamped)",
    },
    {
      run: () => {
        const rendered = stampedRender("multi-directive.ipynb", ["inst-1"]);
        const stripped = stripStamps(parser(), rendered);
        return `no_stamp_markers=${!stripped.includes("dynrt-stamp")} echo_fence_gone=${!stripped.includes("dynrt://echo/run")} ast_fence_kept=${stripped.includes("dynrt://ast/inspect")} prose_kept=${stripped.includes("First echo, then ast:")}`;
      },
      expected: "no_stamp_markers=true echo_fence_gone=true ast_fence_kept=true prose_kept=true",
      testTitle: "strip_stamped removes the stamped section (boundary + fences) and re-renders the rest",
    },
    {
      run: () => {
        const [, code] = codeCellOf("stamped-echo.ipynb");
        const set = extractCell(parser(), code);
        const first = firstUnstamped(set);
        const stamped = [...stampedDirectives(set)].map((s) => `${uriToUriString(s.directive.uri)}@#${s.index}<-${s.chain.join("+")}`);
        return `first=${debugOption(first === undefined ? undefined : uriToUriString(first.uri))} stamped=${debugVec(stamped)} all_stamped=${allStamped(set)}`;
      },
      expected: 'first=Some("dynrt://ast/inspect") stamped=["dynrt://echo/run@#0<-inst-fixture-1"] all_stamped=false',
      testTitle: "fixture stamped-echo.ipynb: pre-stamped echo directive skipped, first un-stamped is ast",
    },
    {
      run: () => {
        const [, code] = codeCellOf("all-stamped.ipynb");
        const set = extractCell(parser(), code);
        const first = firstUnstamped(set);
        return `all_stamped=${allStamped(set)} unstamped=${[...unstamped(set)].length} first=${debugOption(first === undefined ? undefined : uriToUriString(first.uri))} chains=${debugVecVec(stampChains(set))}`;
      },
      expected: 'all_stamped=true unstamped=0 first=None chains=[["inst-fixture-1"], ["inst-fixture-1", "inst-fixture-2"]]',
      testTitle: "fixture all-stamped.ipynb: every directive stamped, multi-id chain read back",
    },
    {
      run: () => {
        const [, code] = codeCellOf("all-stamped.ipynb");
        const stripped = stripStamps(parser(), code);
        return `markers_left=${stripped.includes("dynrt-stamp")} echo_left=${stripped.includes("dynrt://echo/run")} ast_left=${stripped.includes("dynrt://ast/inspect")}`;
      },
      expected: "markers_left=false echo_left=false ast_left=false",
      testTitle: "fixture all-stamped.ipynb: strip_stamped removes both stamped sections entirely",
    },
    {
      run: () => {
        const [, code] = codeCellOf("stamp-chain.ipynb");
        const set = extractCell(parser(), code);
        const first = firstUnstamped(set);
        return `first=${debugOption(first === undefined ? undefined : uriToUriString(first.uri))} chains=${debugVecVec(stampChains(set))}`;
      },
      expected: 'first=Some("dynrt://echo/run") chains=[["inst-a", "inst-b", "inst-c"]]',
      testTitle: "fixture stamp-chain.ipynb: comma-separated chain parsed in hop order",
    },
    {
      run: () => {
        // duplicate tags: same uri+format twice (different bodies), once with another format
        const code = "```toml dynrt://echo/run\none\n```\n\n```toml dynrt://echo/run\ntwo\n```\n\n```json dynrt://echo/run\n{}\n```\n";
        const set = extractCell(parser(), code);
        const bodies = [...unstampedMatching(set, "dynrt://echo/run", "toml")].map((d) => d.body ?? "");
        const jsonCount = [...unstampedMatching(set, "dynrt://echo/run", "json")].length;
        const other = [...unstampedMatching(set, "dynrt://ast/inspect", "toml")].length;
        const withQuery = [...unstampedMatching(set, "dynrt://echo/run?op=run#f", "toml")].length;
        return `bodies=${debugVec(bodies)} json=${jsonCount} other=${other} query_wildcard=${withQuery}`;
      },
      expected: 'bodies=["one", "two"] json=1 other=0 query_wildcard=2',
      testTitle: "unstamped_matching by uri+format: duplicates both found, query/fragment in the search uri are wildcards",
    },
    {
      run: () => {
        // stamp the first echo directive, then search stamped side by uri+format
        const code = "```toml dynrt://echo/run\none\n```\n\n```json dynrt://echo/run\n{}\n```\n";
        const rendered = (() => {
          const p = parser();
          const collector = new DirectiveCollector();
          const root = parseWith(p, code, [collector]);
          const set = Directives.fromDirectives(collector.directives);
          const first = firstUnstamped(set);
          if (first === undefined) throw new Error("no first");
          const stamp = stampDirective(["inst-1"], first.uri);
          insertStamp(root, first, stamp);
          return renderCell(p, root);
        })();
        const set2 = extractCell(parser(), rendered);
        const stampedToml = [...stampedMatching(set2, "dynrt://echo/run", "toml")].map((s) => (s.directive.body ?? "") + "|" + s.chain.join("+"));
        const stampedJson = [...stampedMatching(set2, "dynrt://echo/run", "json")].length;
        const unstampedToml = [...unstampedMatching(set2, "dynrt://echo/run", "toml")].length;
        return `stamped_toml=${debugVec(stampedToml)} stamped_json=${stampedJson} unstamped_toml=${unstampedToml}`;
      },
      expected: 'stamped_toml=["one|inst-1"] stamped_json=0 unstamped_toml=0',
      testTitle: "stamped_matching by uri+format: only the stamped occurrence's format matches; same uri+format duplicates share the stamp",
    },
  ];
  const report = new TestReport("stamp_cases", "md-uri-router-kernel domain: stamp build/insert/read/strip (src/domain/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
