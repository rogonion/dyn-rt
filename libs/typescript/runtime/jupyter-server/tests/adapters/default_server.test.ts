// Data-driven suite for src/adapters/server/default_server.ts (ADR 0004/0009),
// port of libs/rust/runtime/jupyter-server/tests/adapters/default_server.rs:
// the composed DefaultJupyterServer — full protocol flow: contents save ->
// session create -> channel connect -> execute_request -> busy/stream/idle on
// the channel + execute_reply.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { Channel, JsonNotebookCodec, MSG, channelAsStr } from "@dyn-rt/jupyter-protocol";
import { stableString } from "@dyn-rt/reflect";
import { DefaultJupyterServer } from "../../src/index.ts";
import type { ContentModel, CreateSessionRequest } from "../../src/index.ts";
import { StubProvisioner, debugVec, executeRequestMsg, kernelInfoRequestMsg, testCtx, testdata } from "../common.ts";

interface DefaultServerCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

async function serverWithKitchenSink(): Promise<[DefaultJupyterServer, string]> {
  const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
  const codec = new JsonNotebookCodec();
  const notebook = codec.fromJson(testdata("kitchen-sink.ipynb"));
  const model: ContentModel = {
    path: "demo.ipynb",
    content: { Notebook: notebook },
    created: "",
    lastModified: "",
  };
  await server.contents.save("demo.ipynb", model);
  const req: CreateSessionRequest = {
    path: "demo.ipynb",
    kernelName: undefined,
    notebookMetadata: undefined,
  };
  const session = await server.sessions.createOrGet(req);
  return [server, session.kernel.id];
}

test("default_server_cases", async () => {
  const testData: DefaultServerCase[] = [
    {
      run: async () => {
        const [server, kernelId] = await serverWithKitchenSink();
        return `${(await server.kernels.getKernel(kernelId)).name}|${(await server.sessions.list()).length}`;
      },
      expected: "dynrt|1",
      testTitle: "server composes contents+sessions+kernels: session starts the dynrt kernel",
    },
    {
      run: async () => {
        const [server, kernelId] = await serverWithKitchenSink();
        const bus = await server.connect(kernelId);
        const ctx = testCtx("s1");
        // client sends execute_request through the channel
        const request = executeRequestMsg("# hello\n\n```dynrt.args.json\n{}\n```\n", "code-0002");
        bus.send(request);
        const pending = await server.kernels.pollInbox(kernelId);
        const reply = await server.handleMessage(kernelId, pending[0]!, ctx);
        const seen: string[] = [];
        while (bus.outgoing.length > 0) {
          const m = bus.outgoing.shift()!;
          seen.push(`${channelAsStr(m.channel)}:${m.envelope.header.msgType}`);
        }
        const replyMsg = reply.reply!;
        const parentOk = replyMsg.envelope.parentHeader?.msgId === request.envelope.header.msgId;
        return `${debugVec(seen)}|${channelAsStr(replyMsg.channel)}|${replyMsg.envelope.header.msgType}|${parentOk}`;
      },
      expected: '["iopub:status", "iopub:stream", "iopub:status"]|shell|execute_reply|true',
      testTitle: "full flow over the channel: busy -> stream -> idle, then execute_reply",
    },
    {
      run: async () => {
        const [server, kernelId] = await serverWithKitchenSink();
        const ctx = testCtx("s1");
        const req = kernelInfoRequestMsg();
        const reply = await server.handleMessage(kernelId, req, ctx);
        const r = reply.reply!;
        const content = stableString(r.envelope.content);
        return `${r.envelope.header.msgType}|${content.includes("stub-kernel")}`;
      },
      expected: "kernel_info_reply|true",
      testTitle: "kernel_info_request over the composed server",
    },
    {
      run: async () => {
        const [server] = await serverWithKitchenSink();
        const model = await server.contents.get("demo.ipynb", true);
        if ("Notebook" in model.content) return `${model.content.Notebook.cellCount()}`;
        return "not notebook";
      },
      expected: "3",
      testTitle: "notebook stored via the contents service reads back (3 cells)",
    },
    {
      run: async () => {
        const [server, kernelId] = await serverWithKitchenSink();
        await server.kernels.shutdownKernel(kernelId);
        return `${(await server.kernels.listKernels()).length === 0}`;
      },
      expected: "true",
      testTitle: "shutdown_kernel through the composed server",
    },
    {
      run: async () => {
        // channel type sanity: requests go shell, broadcasts come iopub
        return `${channelAsStr(Channel.Shell)}|${MSG.STATUS}`;
      },
      expected: "shell|status",
      testTitle: "channel/msg constants used by the flow",
    },
  ];
  const report = new TestReport("default_server_cases", "jupyter-server adapters inprocess: composed DefaultJupyterServer full flow (src/adapters/server/default_server.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
