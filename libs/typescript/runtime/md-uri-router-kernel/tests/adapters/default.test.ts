// Data-driven suite for src/adapters/kernel/default.ts (ADR 0004/0009),
// mirroring libs/rust/runtime/md-uri-router-kernel/tests/adapters/default.rs:
// the DefaultMdUriRouterKernel as a PURE PROXY over a stub KernelRouter — the
// first UN-stamped directive of an `.ipynb` fixture cell selects the kernel
// via the UriKernelRegistry, the cell is stamped in-band and re-rendered, and
// the original message is forwarded downstream. Fixtures live in
// `libs/testdata/md-uri-router-kernel/` (ADR 0004 tier 2).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import type { KernelReply } from "@dyn-rt/jupyter-server";

import { DefaultMdUriRouterKernel } from "../../src/adapters/kernel/default.ts";
import { PatternUriKernelRegistry } from "../../src/adapters/kernel/pattern_registry.ts";
import type { UriKernelRegistry } from "../../src/domain/kernel.ts";
import { DIRECTIVES_CACHE_KEY, KERNEL_SPEC_NAME, STAMP_URI } from "../../src/domain/kernel.ts";
import { StubRouter, codeCellOf, contentStr, debugVec, executeRequestFlags, kindOf, testCtx } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/**
 * A proxy kernel over a fresh StubRouter, with a registry mapping
 * `dynrt://echo/**` -> echo, `dynrt://ast/**` -> ast, format `yaml` -> echo,
 * `dynrt://self/**` -> dynrt (self-route), `dynrt://fail/**` -> fail.
 */
function proxyKernel(): [DefaultMdUriRouterKernel, StubRouter, UriKernelRegistry] {
  const router = new StubRouter();
  const registry = new PatternUriKernelRegistry();
  registry.registerUri("dynrt://echo/**", "echo");
  registry.registerUri("dynrt://ast/**", "ast");
  registry.registerFormat("yaml", "echo");
  registry.registerUri("dynrt://self/**", KERNEL_SPEC_NAME);
  registry.registerUri("dynrt://fail/**", "fail");
  const kernel = DefaultMdUriRouterKernel.new(router, registry);
  return [kernel, router, registry];
}

/** Executes the first code cell of an `.ipynb` fixture against `kernel`; errors surface as their Display string. */
async function runFixtureCell(kernel: DefaultMdUriRouterKernel, fixture: string, silent: boolean): Promise<KernelReply> {
  const [cellId, code] = codeCellOf(fixture);
  const request = executeRequestFlags(code, cellId, silent);
  try {
    return await kernel.handle(request, testCtx());
  } catch (err) {
    throw new Error(err instanceof Error ? err.message : String(err), { cause: err });
  }
}

/** Runs `fn`, returning the error's Display string on throw (`unwrap_or_else(|| "no error")`). */
async function errOf(fn: () => Promise<unknown> | unknown): Promise<string> {
  try {
    await fn();
    return "no error";
  } catch (err) {
    return err instanceof Error ? err.message : String(err);
  }
}

/** Summarizes: `routed_to|reply_status|broadcasts|exec_count`. */
function summarize(reply: KernelReply, kernel: DefaultMdUriRouterKernel, router: StubRouter): string {
  const head = reply.reply;
  if (head === undefined) throw new Error("no reply");
  const kinds = reply.broadcasts.map(kindOf);
  const routed = router.routed.length > 0 ? router.routed[router.routed.length - 1]![0] : "";
  return `${routed}|${contentStr(head, "status")}|${kinds.join(",")}|${kernel.executionCount()}`;
}

test("proxy_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        const reply = await runFixtureCell(kernel, "echo-by-uri.ipynb", false);
        return summarize(reply, kernel, router);
      },
      expected: "echo|ok|iopub:stream|1",
      testTitle: "echo-by-uri: first directive's uri pattern routes to echo",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        const reply = await runFixtureCell(kernel, "ast-forward.ipynb", false);
        return summarize(reply, kernel, router);
      },
      expected: "ast|ok|iopub:stream|1",
      testTitle: "ast-forward: dynrt://ast/inspect routes to ast",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        const reply = await runFixtureCell(kernel, "by-format.ipynb", false);
        return summarize(reply, kernel, router);
      },
      expected: "echo|ok|iopub:stream|1",
      testTitle: "by-format: a yaml directive routes via format membership (no uri pattern)",
    },
    {
      run: async () => {
        const [kernel] = proxyKernel();
        return await errOf(() => runFixtureCell(kernel, "plain.ipynb", false));
      },
      expected: "kernel error: no kernel matches the cell: cell has no directives to route on",
      testTitle: "plain cell (no directives) -> NoMatchingKernel",
    },
    {
      run: async () => {
        const [kernel] = proxyKernel();
        return await errOf(() => runFixtureCell(kernel, "no-match.ipynb", false));
      },
      expected: "kernel error: no kernel matches the cell: no registry entry matches uri dynrt://unknown/thing format toml",
      testTitle: "no registry entry for the directive -> NoMatchingKernel",
    },
    {
      run: async () => {
        const [kernel] = proxyKernel();
        const code = "```toml dynrt://self/x\n1\n```\n";
        const request = executeRequestFlags(code, "c1", false);
        return await errOf(() => kernel.handle(request, testCtx()));
      },
      expected: "kernel error: md-uri-router-kernel cannot route to its own spec: dynrt",
      testTitle: "registry entry pointing at the router's own spec -> SelfRoute",
    },
    {
      run: async () => {
        const [kernel] = proxyKernel();
        const code = "```toml dynrt://fail/x\n1\n```\n";
        const request = executeRequestFlags(code, "c1", false);
        return await errOf(() => kernel.handle(request, testCtx()));
      },
      expected: "kernel error: downstream kernel exploded",
      testTitle: "downstream kernel error passes straight back",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        const reply = await runFixtureCell(kernel, "echo-by-uri.ipynb", true);
        return summarize(reply, kernel, router);
      },
      expected: "echo|ok||1",
      testTitle: "silent=true clears the broadcasts",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        await runFixtureCell(kernel, "echo-by-uri.ipynb", false);
        const last = router.routed[router.routed.length - 1]!;
        const [, code, cache] = last;
        const hasStamp = code.includes(STAMP_URI);
        const hasStart = code.includes("<!--dynrt-stamp-start-->");
        const hasTarget = code.includes("target=dynrt://echo/run");
        const keepsCell = code.includes("Run the echo kernel:") && code.includes('payload = "hello echo"');
        const cacheOk = cache !== undefined && cache.includes("dynrt://echo/run") && cache.includes('"toml"');
        return `stamp=${hasStamp} start=${hasStart} target=${hasTarget} cell=${keepsCell} cache=${cacheOk}`;
      },
      expected: "stamp=true start=true target=true cell=true cache=true",
      testTitle: "forwarded code carries the in-band stamp next to the first directive, the whole cell, and the envelope cache",
    },
    {
      run: async () => {
        // multi-hop: feed the stamped forwarded code back into the same kernel
        const [kernel, router] = proxyKernel();
        await runFixtureCell(kernel, "multi-directive.ipynb", false);
        const stampedCode = router.routed[router.routed.length - 1]![1];
        const request = executeRequestFlags(stampedCode, "cell-multi", false);
        const reply = await kernel.handle(request, testCtx());
        const routed = router.routed.map(([n]) => n);
        return `routed=${debugVec(routed)} status=${contentStr(reply.reply!, "status")}`;
      },
      expected: 'routed=["echo", "ast"] status=ok',
      testTitle: "hop: the stamped cell fed back routes the NEXT un-stamped directive (ast)",
    },
    {
      run: async () => {
        // feed the twice-stamped cell back: nothing left to route
        const [kernel, router] = proxyKernel();
        await runFixtureCell(kernel, "multi-directive.ipynb", false);
        const code1 = router.routed[router.routed.length - 1]![1];
        const request1 = executeRequestFlags(code1, "cell-multi", false);
        await kernel.handle(request1, testCtx());
        const code2 = router.routed[router.routed.length - 1]![1];
        const request2 = executeRequestFlags(code2, "cell-multi", false);
        return await errOf(() => kernel.handle(request2, testCtx()));
      },
      expected: "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
      testTitle: "all directives stamped -> nothing left to route",
    },
    {
      run: async () => {
        // loop guard: feeding the stamped single-directive cell back in
        // leaves nothing un-stamped to route -> error, no loop
        const [kernel, router] = proxyKernel();
        await runFixtureCell(kernel, "echo-by-uri.ipynb", false);
        const stampedCode = router.routed[router.routed.length - 1]![1];
        const request = executeRequestFlags(stampedCode, "cell-echo", false);
        return await errOf(() => kernel.handle(request, testCtx()));
      },
      expected: "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
      testTitle: "loop guard: a fully-stamped cell errors instead of re-routing",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        const reply = await runFixtureCell(kernel, "stamped-echo.ipynb", false);
        const routed = router.routed[router.routed.length - 1]![0];
        return `${routed}|${contentStr(reply.reply!, "status")}`;
      },
      expected: "ast|ok",
      testTitle: "fixture stamped-echo.ipynb: pre-stamped directive skipped, cell hops to the ast directive",
    },
    {
      run: async () => {
        const [kernel] = proxyKernel();
        return await errOf(() => runFixtureCell(kernel, "all-stamped.ipynb", false));
      },
      expected: "kernel error: no kernel matches the cell: all directives are already stamped; nothing left to route",
      testTitle: "fixture all-stamped.ipynb: fully stamped cell errors (loop guard)",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        await runFixtureCell(kernel, "stamp-chain.ipynb", false);
        const last = router.routed[router.routed.length - 1]!;
        const [name, code] = last;
        const chainExtended = code.includes("chain=inst-a,inst-b,inst-c,");
        return `${name}|chain_extended=${chainExtended}`;
      },
      expected: "echo|chain_extended=true",
      testTitle: "fixture stamp-chain.ipynb: routed to echo, new stamp extends the existing chain with this instance id",
    },
    {
      run: async () => {
        const [kernel, , registry] = proxyKernel();
        const info = kernel.info();
        return `${info.implementation}|${info.languageInfo.name}|${kernel.instanceId() === ""}|registry_len=${registry.len()}`;
      },
      expected: "dyn-rt-md-uri-router-kernel|markdown|false|registry_len=5",
      testTitle: "info + registry() accessor exposes the shared registry",
    },
    {
      run: async () => {
        const [kernel, router] = proxyKernel();
        // override the registry with a fresh one that routes everything to ast
        const custom = new PatternUriKernelRegistry();
        custom.registerUri("*://**", "ast");
        kernel.setRegistry(custom);
        const reply = await runFixtureCell(kernel, "echo-by-uri.ipynb", false);
        return `${router.routed[router.routed.length - 1]![0]}|${contentStr(reply.reply!, "status")}`;
      },
      expected: "ast|ok",
      testTitle: "set_registry overrides the registry wholesale (dynrt://echo/run now -> ast)",
    },
  ];
  const report = new TestReport("proxy_cases", "md-uri-router-kernel adapters: DefaultMdUriRouterKernel proxy flow over stub router + ipynb fixtures (src/adapters/kernel/default.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("cache_metadata_key_is_written", async () => {
  const [kernel, router] = proxyKernel();
  await runFixtureCell(kernel, "echo-by-uri.ipynb", false);
  const last = router.routed[router.routed.length - 1]!;
  const cache = last[2];
  if (cache === undefined) {
    throw new Error(`forwarded envelope metadata must carry ${DIRECTIVES_CACHE_KEY}`);
  }
});
