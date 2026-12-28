// Data-driven suite over the shared `libs/testdata/key-router-kernel/*.ipynb`
// fixtures (ADR 0004 tier 2), mirroring
// libs/rust/runtime/key-router-kernel/tests/adapters/fixtures.rs: each
// fixture's code cell is executed through `DefaultKeyRouterKernel` over a
// stub `KernelRouter`, and the typed-builder equivalent
// (`LookupPayload.toDirective`/`toFence`) must route the SAME cell —
// showcasing that the wire format (toml/json) and the construction path (raw
// fixture vs typed builders) work the same way.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";

import type { LookupRegistry } from "../../src/domain/processor.ts";
import { DefaultKeyRouterKernel } from "../../src/adapters/kernel/default.ts";
import { LookupPayload } from "../../src/adapters/directives.ts";
import { StubRouter, codeCellOf, errorText, executeRequestFlags, registryWithHashmapKey, registryWithJsonpathRef, replyStatus } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/**
 * Runs `code` through a fresh DefaultKeyRouterKernel with `registry` and a
 * stub router; summarizes as `status|routedTo|injected|<error>` where
 * `injected` says whether the forwarded cell carries the resolved
 * `dynrt://fn-kernel/invoke` fence.
 */
async function runCell(code: string, registry: LookupRegistry): Promise<string> {
  const router = StubRouter.new();
  const kernel = DefaultKeyRouterKernel.new(registry, router);
  const request = executeRequestFlags(code, "cell-1", false);
  const reply = await kernel.handle(request, defaultExecutionContext());
  const status = replyStatus(reply.reply!)!;
  const [routedTo, forwarded] = router.routed[0] ?? ["", ""];
  let injected = false;
  if (forwarded !== "") {
    injected = [...extract(forwarded).asSlice()].some((d) => uriToUriString(d.uri) === "dynrt://fn-kernel/invoke");
  }
  const error = reply.broadcasts
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .flatMap((m) => {
      const t = errorText(m);
      return t === undefined ? [] : [t];
    })
    .join(",");
  return `${status}|${routedTo}|${injected}|${error}`;
}

test("fixture_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => await runCell(codeCellOf("lookup-hashmap.ipynb")[1], registryWithHashmapKey()),
      expected: "ok|dynrt|true|",
      testTitle: "lookup-hashmap.ipynb (number key 42, default processor) -> resolved directive injected, routed to dynrt",
    },
    {
      run: async () => await runCell(codeCellOf("lookup-jsonpath.ipynb")[1], registryWithJsonpathRef()),
      expected: "ok|dynrt|true|",
      testTitle: "lookup-jsonpath.ipynb (type=jsonpath key=$.refs.add) -> resolved + routed to dynrt",
    },
    {
      run: async () => {
        // same lookup as lookup-jsonpath.ipynb but json wire format
        const json = await runCell(codeCellOf("lookup-jsonpath-json.ipynb")[1], registryWithJsonpathRef());
        const toml = await runCell(codeCellOf("lookup-jsonpath.ipynb")[1], registryWithJsonpathRef());
        return `${json}|${toml}`;
      },
      expected: "ok|dynrt|true||ok|dynrt|true|",
      testTitle: "lookup-jsonpath-json.ipynb (json format) resolves the same as the toml fixture",
    },
    {
      run: async () => await runCell(codeCellOf("lookup-unknown-key.ipynb")[1], registryWithJsonpathRef()),
      expected: "error||false|no reference matches key '$.refs.missing'",
      testTitle: "lookup-unknown-key.ipynb -> UnknownReference in-band error, nothing routed",
    },
    {
      run: async () => await runCell(codeCellOf("lookup-unknown-processor.ipynb")[1], registryWithJsonpathRef()),
      expected: "error||false|unknown lookup processor type: 'kafka'",
      testTitle: "lookup-unknown-processor.ipynb -> UnknownProcessor error",
    },
    {
      run: async () => {
        // typed-builder equivalent of lookup-jsonpath.ipynb routes the SAME cell
        const fixtureCode = codeCellOf("lookup-jsonpath.ipynb")[1];
        const fixtureOutcome = await runCell(fixtureCode, registryWithJsonpathRef());
        const typedCell = LookupPayload.jsonpath("$.refs.add").toFence("toml");
        const typedOutcome = await runCell(typedCell, registryWithJsonpathRef());
        return `${fixtureOutcome}|${typedOutcome}|${fixtureOutcome === typedOutcome}`;
      },
      expected: "ok|dynrt|true||ok|dynrt|true||true",
      testTitle: "fixture cell == typed LookupPayload-built cell (jsonpath lookup)",
    },
    {
      run: async () => {
        // typed-builder equivalent of lookup-hashmap.ipynb
        const fixtureOutcome = await runCell(codeCellOf("lookup-hashmap.ipynb")[1], registryWithHashmapKey());
        const typedCell = LookupPayload.hashmap(42).toFence("toml");
        const typedOutcome = await runCell(typedCell, registryWithHashmapKey());
        return `${fixtureOutcome}|${typedOutcome}|${fixtureOutcome === typedOutcome}`;
      },
      expected: "ok|dynrt|true||ok|dynrt|true||true",
      testTitle: "fixture cell == typed LookupPayload-built cell (hashmap number key)",
    },
  ];
  const report = new TestReport(
    "key_router_ipynb_fixture_cases",
    "key-router-kernel adapters: shared .ipynb fixtures (libs/testdata/key-router-kernel/) executed through DefaultKeyRouterKernel; typed-builder cells route the same (src/adapters/kernel/default.ts + src/adapters/directives.ts)",
  );
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
