// Data-driven suite for src/adapters/kernel/default.ts + mod.ts (ADR
// 0004/0009): DefaultJsEvalKernel info/handle/interrupt/shutdown bookkeeping,
// JsEvalKernelProvisioner spec/launch, registerOn onto a router provisioner,
// and full end-to-end flows — DefaultJupyterClient -> DefaultJupyterServer ->
// the `dynrt` md-uri-router-kernel proxy -> the js-eval leaf executing a
// `dynrt://js-eval/run` js fence (routed by uri pattern + format), plus a
// session bound directly to the `js-eval` spec.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { Channel, MSG, newHeader } from "@dyn-rt/jupyter-protocol";
import { emptyNotebook } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelSpec } from "@dyn-rt/jupyter-server";
import { defaultExecutionContext } from "@dyn-rt/jupyter-server";
import { MdUriRouterKernelProvisioner, composeLocalServer } from "@dyn-rt/md-uri-router-kernel";
import { asMap, asSequence, scalarString } from "@dyn-rt/reflect";

import { DefaultJsEvalKernel } from "../../src/adapters/kernel/default.ts";
import type { RouterProvisioner } from "../../src/adapters/kernel/mod.ts";
import { JS_EVAL_SPEC_NAME, JS_EVAL_URI_PATTERN, JsEvalKernelProvisioner, registerOn } from "../../src/adapters/kernel/mod.ts";
import { executeRequestOf, replyStatus, resultText, runCell } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** A stub router provisioner capturing registerKernel calls (for registerOn). */
class StubRouterProvisioner implements RouterProvisioner {
  readonly registered: [KernelSpec, () => KernelBackend][] = [];
  registerKernel(spec: KernelSpec, factory: () => KernelBackend): void {
    this.registered.push([spec, factory]);
  }
}

/** Builds a shell request Message of an arbitrary `msgType` with `content`. */
function rawRequest(msgType: string, content: unknown): Message {
  return {
    envelope: {
      header: newHeader(msgType, "s1", "tester"),
      parentHeader: null,
      metadata: {},
      content,
      buffers: [],
    },
    channel: Channel.Shell,
  };
}

/** The execute_result texts of an outcome's outputs. */
function resultTexts(outputs: Message[]): string[] {
  return outputs
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
}

/** Builds a client over an in-process server whose provisioner serves `dynrt` + the registered specs. */
async function e2eClient(): Promise<DefaultJupyterClient<LocalTransport>> {
  const provisioner = new MdUriRouterKernelProvisioner();
  registerOn(provisioner);
  const server = composeLocalServer(provisioner);
  const client = new DefaultJupyterClient(new LocalTransport(server), "client-session", "tester");
  await client.saveContents("demo.ipynb", { path: "", content: { Notebook: emptyNotebook() }, created: "", lastModified: "" });
  return client;
}

test("kernel_adapter_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        const info = kernel.info();
        return `${info.protocolVersion}|${info.implementation}|${info.languageInfo.name}|${info.languageInfo.version}|${info.languageInfo.mimetype}|${info.languageInfo.fileExtension}`;
      },
      expected: "5.4|js-eval-kernel|typescript|1.0.0|text/typescript|.ts",
      testTitle: "info(): protocol 5.4, implementation js-eval-kernel, typescript language info",
    },
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        const r1 = await kernel.handle(executeRequestOf(runCell("21 * 2")), defaultExecutionContext());
        const r2 = await kernel.handle(executeRequestOf(runCell("6 * 7")), defaultExecutionContext());
        if (r1.reply === undefined || r2.reply === undefined) throw new Error("no reply");
        return `${replyStatus(r1.reply)}|${replyStatus(r2.reply)}|${kernel.executionCount()}`;
      },
      expected: "ok|ok|2",
      testTitle: "handle(): two execute_requests -> ok replies, executionCount bookkeeping 2",
    },
    {
      run: async () => {
        const kernel = DefaultJsEvalKernel.new();
        kernel.interrupt();
        const wasInterrupted = kernel.interrupted();
        await kernel.handle(executeRequestOf(runCell("1")), defaultExecutionContext());
        const afterRun = kernel.interrupted();
        kernel.shutdown(true);
        kernel.shutdown(false);
        return `${wasInterrupted}|${afterRun}|${kernel.shutdowns().join(",")}`;
      },
      expected: "true|false|true,false",
      testTitle: "interrupt() sets the flag (cleared by the next execute); shutdown(restart) records",
    },
    {
      run: async () => {
        // shutdown_request / interrupt_request messages + unknown msg_type
        const kernel = DefaultJsEvalKernel.new();
        const sd = await kernel.handle(rawRequest(MSG.SHUTDOWN_REQUEST, { restart: true }), defaultExecutionContext());
        const ir = await kernel.handle(rawRequest(MSG.INTERRUPT_REQUEST, {}), defaultExecutionContext());
        let unknown = false;
        try {
          await kernel.handle(rawRequest("bogus_request", {}), defaultExecutionContext());
        } catch {
          unknown = true;
        }
        if (sd.reply === undefined || ir.reply === undefined) throw new Error("no reply");
        return `${sd.reply.envelope.header.msgType}|${ir.reply.envelope.header.msgType}|${kernel.shutdowns().join(",")}|${kernel.interrupted()}|${unknown}`;
      },
      expected: "shutdown_reply|interrupt_reply|true|true|true",
      testTitle: "handle(): shutdown/interrupt requests reply and record; unknown msg_type throws",
    },
    {
      run: async () => {
        // evaluator seam: DefaultJsEvalKernel.new() defaults to the plain-eval evaluator; custom impl plugs in
        const kernel = DefaultJsEvalKernel.new();
        const custom = DefaultJsEvalKernel.new({ evalScript: async (code) => `custom:${code}` });
        const reply = await custom.handle(executeRequestOf(runCell("1 + 1")), defaultExecutionContext());
        const result = reply.broadcasts.find((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT);
        return `${kernel.evaluator().constructor.name}|${result !== undefined ? resultText(result) : ""}`;
      },
      expected: "PlainEvalScriptEvaluator|custom:1 + 1",
      testTitle: "the ScriptEvaluator port is the override seam (default PlainEvalScriptEvaluator; custom impl works)",
    },
    {
      run: async () => {
        const provisioner = JsEvalKernelProvisioner.new();
        const spec = JsEvalKernelProvisioner.spec();
        const specs = provisioner.listSpecs();
        const meta = asMap(spec.metadata);
        const patterns = meta !== undefined ? asSequence(meta["uri_patterns"]) : undefined;
        const formats = meta !== undefined ? asSequence(meta["formats"]) : undefined;
        return `${spec.name}|${specs.length}|${patterns?.join(",")}|${formats?.map(scalarString).join(",")}|${JS_EVAL_URI_PATTERN}|${JS_EVAL_SPEC_NAME}`;
      },
      expected: "js-eval|1|dynrt://js-eval/**|js,javascript,mjs|dynrt://js-eval/**|js-eval",
      testTitle: "spec(): name js-eval + uri_patterns/formats metadata (seeds the router registry)",
    },
    {
      run: async () => {
        const provisioner = JsEvalKernelProvisioner.new();
        const backend = await provisioner.launch(JS_EVAL_SPEC_NAME, undefined);
        let unknown = false;
        try {
          await provisioner.launch("other", undefined);
        } catch {
          unknown = true;
        }
        return `${backend.info().implementation}|${unknown}`;
      },
      expected: "js-eval-kernel|true",
      testTitle: "launch js-eval ok; unknown spec -> UnknownKernel",
    },
    {
      run: async () => {
        // registerOn registers the js-eval spec + a factory on the router provisioner
        const stub = new StubRouterProvisioner();
        registerOn(stub);
        const [spec, factory] = stub.registered[0]!;
        const backend = factory();
        return `${spec.name}|${stub.registered.length}|${backend.info().implementation}`;
      },
      expected: "js-eval|1|js-eval-kernel",
      testTitle: "registerOn wires the js-eval spec + DefaultJsEvalKernel factory onto a router provisioner",
    },
  ];
  const report = new TestReport(
    "js_eval_kernel_adapter_cases",
    "js-eval-kernel adapters kernel: DefaultJsEvalKernel info/handle/interrupt/shutdown + provisioner + registerOn (src/adapters/kernel/default.ts + mod.ts)",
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

test("end_to_end_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        // END-TO-END through the router: session on `dynrt`, a js fence tagged
        // dynrt://js-eval/run is routed (uri pattern + js format) to the js-eval leaf
        const client = await e2eClient();
        const session = await client.openSession("demo.ipynb", "dynrt");
        const outcome = await client.execute(session.kernel.id, runCell("21 * 2"), "cell-1", session.id);
        const kernels = (await client.listKernels())
          .map((k) => k.name)
          .sort();
        return `${session.kernel.name}|${replyStatus(outcome.reply)}|${resultTexts(outcome.outputs).join(",")}|${kernels.join(",")}`;
      },
      expected: "dynrt|ok|42|dynrt,js-eval",
      testTitle: "e2e: dynrt router routes the js-eval run fence to the js-eval leaf -> execute_result 42",
    },
    {
      run: async () => {
        // e2e: REPL-like state across two executions through the routed session
        const client = await e2eClient();
        const session = await client.openSession("demo.ipynb", "dynrt");
        const out1 = await client.execute(session.kernel.id, runCell("var e2eCounter = 40; e2eCounter + 2"), "c1", session.id);
        const out2 = await client.execute(session.kernel.id, runCell("e2eCounter + 3", "mjs"), "c2", session.id);
        return `${resultTexts(out1.outputs).join(",")}|${resultTexts(out2.outputs).join(",")}`;
      },
      expected: "42|43",
      testTitle: "e2e: global-scope binding from cell 1 visible in cell 2 through the router (mjs fence) -> 42 then 43",
    },
    {
      run: async () => {
        // e2e: session bound DIRECTLY to the js-eval spec
        const client = await e2eClient();
        const session = await client.openSession("demo.ipynb", JS_EVAL_SPEC_NAME);
        const outcome = await client.execute(session.kernel.id, runCell("({ ok: true })"), "cell-1", session.id);
        return `${session.kernel.name}|${replyStatus(outcome.reply)}|${resultTexts(outcome.outputs).join(",")}`;
      },
      expected: "js-eval|ok|{ok:true}",
      testTitle: "e2e: direct session on the js-eval spec executes the run fence -> {ok:true}",
    },
  ];
  const report = new TestReport(
    "js_eval_end_to_end_cases",
    "js-eval-kernel adapters kernel: DefaultJupyterClient -> DefaultJupyterServer -> dynrt router -> js-eval leaf, plus direct js-eval session (src/adapters/kernel/mod.ts)",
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
