// Data-driven suite for src/adapters/kernel/default.ts (ADR 0004/0009),
// mirroring libs/rust/runtime/key-router-kernel/tests/adapters/default.rs:
// the DefaultKeyRouterKernel as a MIDDLEWARE over a stub KernelRouter — a
// lookup cell is resolved via its processor, the resolved directive injected,
// and the whole cell routed back to the `dynrt` spec; error paths produce an
// in-band error broadcast + error execute_reply.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import type { ExecutionContext, KernelReply } from "@dyn-rt/jupyter-server";
import { ServerError } from "@dyn-rt/jupyter-server";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";
import { KERNEL_SPEC_NAME } from "@dyn-rt/md-uri-router-kernel";

import type { KernelRouter } from "../../src/domain/kernel.ts";
import { DefaultKeyRouterKernel } from "../../src/adapters/kernel/default.ts";
import { StubRouter, errorText, executeRequestFlags, lookupCell, lookupCellTyped, registryWithHashmapKey, registryWithJsonpathRef, replyStatus } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** A router that always fails (for the downstream-failure case). */
class FailRouter implements KernelRouter {
  async route(_kernelName: string, _message: Message, _ctx: ExecutionContext): Promise<KernelReply> {
    throw ServerError.kernel("downstream kernel exploded");
  }
}

test("kernel_cases", async () => {
  const ctx = defaultExecutionContext();
  const testData: Case[] = [
    {
      run: async () => {
        // happy path (jsonpath): lookup cell resolved + routed back to dynrt
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithJsonpathRef(), router);
        const request = executeRequestFlags(lookupCellTyped("jsonpath", '"$.refs.add"'), "c1", false);
        const reply = await kernel.handle(request, ctx);
        const [name, code] = router.routed[0]!;
        const directives = [...extract(code).asSlice()].map((d) => uriToUriString(d.uri));
        return `${name}|${replyStatus(reply.reply!)!}|${directives.join(" ")}|${kernel.executionCount()}`;
      },
      expected: "dynrt|ok|dynrt://key-router-kernel/lookup dynrt://fn-kernel/invoke|1",
      testTitle: "execute: jsonpath lookup resolved, resolved directive injected, cell routed back to 'dynrt'",
    },
    {
      run: async () => {
        // happy path (hashmap default): numeric key, no type field
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey(), router);
        const request = executeRequestFlags(lookupCell("42"), "c1", false);
        const reply = await kernel.handle(request, ctx);
        const [, code] = router.routed[0]!;
        return `${replyStatus(reply.reply!)!}|${code.includes("dynrt://fn-kernel/invoke")}`;
      },
      expected: "ok|true",
      testTitle: "execute: default hashmap lookup with key 42 injects the resolved directive",
    },
    {
      run: async () => {
        // unknown key -> in-band error, nothing routed
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey(), router);
        const request = executeRequestFlags(lookupCell("43"), "c1", false);
        const reply = await kernel.handle(request, ctx);
        const status = replyStatus(reply.reply!)!;
        const errs = reply.broadcasts
          .filter((m) => m.envelope.header.msgType === MSG.ERROR)
          .flatMap((m) => {
            const t = errorText(m);
            return t === undefined ? [] : [t];
          });
        return `${status}|${errs.join(",")}|${router.routed.length}`;
      },
      expected: "error|no reference matches key '43'|0",
      testTitle: "unknown lookup key: nothing routed; error broadcast + error execute_reply",
    },
    {
      run: async () => {
        // silent=true suppresses the error broadcast
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey(), router);
        const request = executeRequestFlags(lookupCell("43"), "c1", true);
        const reply = await kernel.handle(request, ctx);
        const status = replyStatus(reply.reply!)!;
        return `${status}|${reply.broadcasts.length}`;
      },
      expected: "error|0",
      testTitle: "silent execution suppresses the iopub error broadcast",
    },
    {
      run: async () => {
        // no lookup directive at all -> LookupParse
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithJsonpathRef(), router);
        const request = executeRequestFlags('```toml dynrt://fn-kernel/invoke\nfn_name = "add"\n```\n', "c1", false);
        const reply = await kernel.handle(request, ctx);
        const status = replyStatus(reply.reply!)!;
        const errs = reply.broadcasts
          .filter((m) => m.envelope.header.msgType === MSG.ERROR)
          .flatMap((m) => {
            const t = errorText(m);
            return t === undefined ? [] : [t];
          });
        return `${status}|${errs.join(",")}`;
      },
      expected: "error|lookup parse error: no dynrt://key-router-kernel/lookup directive in cell",
      testTitle: "cell without a lookup directive -> LookupParse error outcome",
    },
    {
      run: async () => {
        // no router wired -> NoRouter
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey());
        const request = executeRequestFlags(lookupCell("42"), "c1", false);
        const reply = await kernel.handle(request, ctx);
        const status = replyStatus(reply.reply!)!;
        const errs = reply.broadcasts
          .filter((m) => m.envelope.header.msgType === MSG.ERROR)
          .flatMap((m) => {
            const t = errorText(m);
            return t === undefined ? [] : [t];
          });
        return `${status}|${errs.join(",")}`;
      },
      expected: "error|key-router-kernel has no router wired (call wire_router)",
      testTitle: "execute without a wired router -> NoRouter error outcome",
    },
    {
      run: async () => {
        // setRouter after construction (the wireRouter flow)
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey());
        kernel.setRouter(router);
        const request = executeRequestFlags(lookupCell("42"), "c1", false);
        const reply = await kernel.handle(request, ctx);
        return `${replyStatus(reply.reply!)!}|${router.routed.length}`;
      },
      expected: "ok|1",
      testTitle: "setRouter after construction makes routing work",
    },
    {
      run: async () => {
        // unknown op path under the authority
        const router = StubRouter.new();
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey(), router);
        const request = executeRequestFlags("```toml dynrt://key-router-kernel/other\nkey = 42\n```\n", "c1", false);
        const reply = await kernel.handle(request, ctx);
        const errs = reply.broadcasts
          .filter((m) => m.envelope.header.msgType === MSG.ERROR)
          .flatMap((m) => {
            const t = errorText(m);
            return t === undefined ? [] : [t];
          });
        return errs.join(",");
      },
      expected: "lookup parse error: unknown op path /other under dynrt://key-router-kernel/",
      testTitle: "directive under the authority but not /lookup -> unknown-op LookupParse",
    },
    {
      run: async () => {
        // downstream router failure -> Adapter error outcome
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey());
        kernel.setRouter(new FailRouter());
        const request = executeRequestFlags(lookupCell("42"), "c1", false);
        const reply = await kernel.handle(request, ctx);
        const status = replyStatus(reply.reply!)!;
        const errs = reply.broadcasts
          .filter((m) => m.envelope.header.msgType === MSG.ERROR)
          .flatMap((m) => {
            const t = errorText(m);
            return t === undefined ? [] : [t];
          });
        return `${status}|${errs.join(",")}`;
      },
      expected: "error|key-router-kernel adapter failed: kernel error: downstream kernel exploded",
      testTitle: "downstream route() failure -> Adapter error outcome",
    },
    {
      run: async () => {
        // lifecycle bookkeeping
        const kernel = DefaultKeyRouterKernel.new(registryWithHashmapKey());
        kernel.interrupt();
        const before = kernel.interrupted();
        const request = executeRequestFlags("# plain markdown\n", "c1", false);
        await kernel.handle(request, ctx);
        const after = kernel.interrupted();
        kernel.shutdown(true);
        kernel.shutdown(false);
        return `${before}|${after}|${kernel.executionCount()}|${kernel.shutdowns().join(",")}`;
      },
      expected: "true|false|1|true,false",
      testTitle: "interrupt/shutdown bookkeeping; execution clears the interrupt flag",
    },
    {
      run: async () => KERNEL_SPEC_NAME,
      expected: "dynrt",
      testTitle: "routes back to the 'dynrt' md-uri-router-kernel spec",
    },
  ];
  const report = new TestReport("key_router_kernel_cases", "key-router-kernel adapters: DefaultKeyRouterKernel middleware (src/adapters/kernel/default.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
