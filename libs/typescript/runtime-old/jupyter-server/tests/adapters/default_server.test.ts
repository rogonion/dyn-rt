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
  run: () => string;
  expected: string;
}

function serverWithKitchenSink(): [DefaultJupyterServer, string] {
  const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
  const codec = new JsonNotebookCodec();
  const notebook = codec.fromJson(testdata("kitchen-sink.ipynb"));
  const model: ContentModel = {
    path: "demo.ipynb",
    content: { Notebook: notebook },
    created: "",
    lastModified: "",
  };
  server.contents.save("demo.ipynb", model);
  const req: CreateSessionRequest = {
    path: "demo.ipynb",
    kernelName: undefined,
    notebookMetadata: undefined,
  };
  const session = server.sessions.createOrGet(req);
  return [server, session.kernel.id];
}

test("default_server_cases", () => {
  const testData: DefaultServerCase[] = [
    {
      run: () => {
        const [server, kernelId] = serverWithKitchenSink();
        return `${server.kernels.getKernel(kernelId).name}|${server.sessions.list().length}`;
      },
      expected: "dynrt|1",
      testTitle: "server composes contents+sessions+kernels: session starts the dynrt kernel",
    },
    {
      run: () => {
        const [server, kernelId] = serverWithKitchenSink();
        const bus = server.connect(kernelId);
        const ctx = testCtx("s1");
        // client sends execute_request through the channel
        const request = executeRequestMsg("# hello\n\n```dynrt.args.json\n{}\n```\n", "code-0002");
        bus.send(request);
        const pending = server.kernels.pollInbox(kernelId);
        const reply = server.handleMessage(kernelId, pending[0]!, ctx);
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
      run: () => {
        const [server, kernelId] = serverWithKitchenSink();
        const ctx = testCtx("s1");
        const req = kernelInfoRequestMsg();
        const reply = server.handleMessage(kernelId, req, ctx);
        const r = reply.reply!;
        const content = stableString(r.envelope.content);
        return `${r.envelope.header.msgType}|${content.includes("stub-kernel")}`;
      },
      expected: "kernel_info_reply|true",
      testTitle: "kernel_info_request over the composed server",
    },
    {
      run: () => {
        const [server] = serverWithKitchenSink();
        const model = server.contents.get("demo.ipynb", true);
        if ("Notebook" in model.content) return `${model.content.Notebook.cellCount()}`;
        return "not notebook";
      },
      expected: "3",
      testTitle: "notebook stored via the contents service reads back (3 cells)",
    },
    {
      run: () => {
        const [server, kernelId] = serverWithKitchenSink();
        server.kernels.shutdownKernel(kernelId);
        return `${server.kernels.listKernels().length === 0}`;
      },
      expected: "true",
      testTitle: "shutdown_kernel through the composed server",
    },
    {
      run: () => {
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
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
