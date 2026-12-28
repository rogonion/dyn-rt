// Data-driven suite for src/adapters/kernel/default.ts (ADR 0004/0009),
// mirroring libs/rust/runtime/fn-kernel/tests/adapters/default.rs:
// DefaultFnKernel handle() (the composite FnKernel port's executeCell flow)
// over invoke + ctx directives, silent flag, errors, direct invoke().

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { executeRequest, MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import type { KernelReply } from "@dyn-rt/jupyter-server";
import { asMap, scalarNumber } from "@dyn-rt/reflect";

import { argI64, DefaultFnRegistry } from "../../src/adapters/registry.ts";
import { DefaultFnKernel } from "../../src/adapters/kernel/default.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { registerFn } from "../../src/domain/kernel.ts";
import { cell, cell2, debugOptNum, errorText, invokeCellAdd, registryWithBasics, registryWithCtxReader, replyStatus, resultText } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Runs one cell through `kernel.handle`, returning `status|broadcast texts`. */
async function runCell(kernel: DefaultFnKernel, code: string): Promise<[string, string[]]> {
  const req = executeRequest(code, "cell-1", "s1", "tester");
  const reply: KernelReply = await kernel.handle(req, defaultExecutionContext());
  if (reply.reply === undefined) throw new Error("no reply");
  const status = replyStatus(reply.reply);
  if (status === undefined) throw new Error("no status");
  const texts = reply.broadcasts.flatMap((m: Message) => {
    if (m.envelope.header.msgType === MSG.EXECUTE_RESULT) {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    }
    if (m.envelope.header.msgType === MSG.ERROR) {
      const text = errorText(m);
      return text === undefined ? [] : [`ERR:${text}`];
    }
    return [];
  });
  return [status, texts];
}

test("fn_kernel_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const kernel = DefaultFnKernel.new(registryWithBasics(), undefined);
        const [status, texts] = await runCell(kernel, invokeCellAdd());
        return `${status}|${texts.join(",")}|${kernel.executionCount()}`;
      },
      expected: "ok|42|1",
      testTitle: "invoke directive executes the registered fn -> execute_result 42",
    },
    {
      run: async () => {
        // ctx/set then invoke read_ctx in ONE cell: both processed in order
        const kernel = DefaultFnKernel.new(registryWithCtxReader(), undefined);
        const code = cell2("dynrt://fn-kernel/ctx/set", 'key = "answer"\nvalue = 42\n', "dynrt://fn-kernel/invoke", 'fn_name = "read_ctx"\n');
        const [status, texts] = await runCell(kernel, code);
        return `${status}|${texts.join(",")}`;
      },
      expected: "ok|42,42",
      testTitle: "multi-op cell: ctx/set then invoke in one execution, ctx visible to the fn",
    },
    {
      run: async () => {
        const kernel = DefaultFnKernel.new(registryWithBasics(), undefined);
        const code = cell("dynrt://fn-kernel/ctx/get", 'key = "missing"\n');
        const [status, texts] = await runCell(kernel, code);
        return `${status}|${texts.join(",")}`;
      },
      expected: "error|ERR:ctx error: ctx has no key 'missing'",
      testTitle: "ctx/get on a missing key -> in-band error broadcast + error status",
    },
    {
      run: async () => {
        const kernel = DefaultFnKernel.new(registryWithBasics(), undefined);
        const code = cell2("dynrt://fn-kernel/ctx/set", 'key = "k"\nvalue = "v"\n', "dynrt://fn-kernel/ctx/keys", "");
        const [status, texts] = await runCell(kernel, code);
        return `${status}|${texts.join(",")}`;
      },
      expected: "ok|v,[k]",
      testTitle: "ctx/set then ctx/keys in one cell",
    },
    {
      run: async () => {
        const kernel = DefaultFnKernel.new(registryWithBasics(), undefined);
        const code = cell("dynrt://fn-kernel/invoke", 'fn_name = "nope"\n');
        const [status, texts] = await runCell(kernel, code);
        return `${status}|${texts.join(",")}`;
      },
      expected: "error|ERR:unknown fn: nope",
      testTitle: "invoke of unknown fn -> UnknownFn error (not wrapped: resolution failed before any fn ran)",
    },
    {
      run: async () => {
        // silent=true suppresses broadcasts but still executes + replies
        const kernel = DefaultFnKernel.new(registryWithBasics(), undefined);
        const req = executeRequest(invokeCellAdd(), "cell-1", "s1", "tester");
        const content = asMap(req.envelope.content);
        if (content === undefined) throw new Error("content not a map");
        content["silent"] = true;
        const reply = await kernel.handle(req, defaultExecutionContext());
        if (reply.reply === undefined) throw new Error("no reply");
        const status = replyStatus(reply.reply);
        return `${status}|${reply.broadcasts.length}`;
      },
      expected: "ok|0",
      testTitle: "silent execute: no broadcasts, still an ok execute_reply",
    },
    {
      run: async () => {
        const registry = registryWithBasics();
        const ctx = FnContext.new();
        const kernel = DefaultFnKernel.new(registry, ctx);
        // manage the shared registry AFTER kernel construction
        registerFn(kernel.registry(), "triple", (args) => argI64(args, "x") * 3);
        const v = kernel.invoke("triple", { x: 7 });
        return debugOptNum(scalarNumber(v));
      },
      expected: "Some(21)",
      testTitle: "registry() lets a program register fns after the kernel exists; invoke() is in-process",
    },
    {
      run: async () => {
        const kernel = DefaultFnKernel.new(undefined, undefined);
        const [status, texts] = await runCell(kernel, "no directives here\n");
        return `${status}|${texts.join(",")}`;
      },
      expected: "error|ERR:invoke parse error: no dynrt://fn-kernel/* directive in cell",
      testTitle: "cell without our directive -> InvokeParse error",
    },
  ];
  const report = new TestReport("fn_kernel_cases", "fn-kernel adapters: DefaultFnKernel handle() over invoke/ctx directives (src/adapters/kernel/default.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
