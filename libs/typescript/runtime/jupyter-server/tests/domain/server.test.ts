// Data-driven suite for src/domain/server (ADR 0004/0009), port of
// libs/rust/runtime/jupyter-server/tests/domain/server.rs: model shapes and
// the composite Server port.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MSG, executeRequest } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { DefaultJupyterServer, KernelChannelBus, defaultExecutionContext, defaultKernelReply, emptyNotebook } from "../../src/index.ts";
import type {
  Checkpoint,
  ContentModel,
  CreateSessionRequest,
  ExecutionContext,
  KernelInfo,
  KernelModel,
  KernelProvisioner,
  KernelSpec,
  PatchSessionRequest,
  Server,
  SessionModel,
} from "../../src/index.ts";
import { StubProvisioner, kernelInfoRequestMsg } from "../common.ts";

interface DomainCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/**
 * Drives a server through the COMPOSITE `Server` port only — proving any
 * `Server` gets the composed flows (openNotebookSession + handle).
 */
async function driveViaServerPort(server: Server): Promise<string> {
  await server.save("demo.ipynb", {
    path: "",
    content: { Notebook: emptyNotebook() },
    created: "",
    lastModified: "",
  });
  const session = await server.openNotebookSession("demo.ipynb", undefined);
  const reply = await server.handle(session.kernel.id, executeRequest("# hi", "cell-1", "s1", "tester"), defaultExecutionContext());
  return `${session.kernel.name}|${reply.reply!.envelope.header.msgType}|${reply.broadcasts.filter((m) => m.envelope.header.msgType === MSG.STREAM).length}`;
}

test("domain_server_cases", async () => {
  const testData: DomainCase[] = [
    {
      run: async () => {
        const info: KernelInfo = {
          protocolVersion: "5.4",
          implementation: "k",
          languageInfo: {
            name: "markdown",
            version: "5.4",
            mimetype: "text/markdown",
            fileExtension: ".md",
          },
          banner: "b",
        };
        return `${info.protocolVersion}|${info.implementation}|${info.languageInfo.name}`;
      },
      expected: "5.4|k|markdown",
      testTitle: "KernelInfo/LanguageInfo shapes",
    },
    {
      run: async () => {
        const spec: KernelSpec = {
          name: "dynrt",
          displayName: "dyn-rt",
          language: "markdown",
          metadata: {},
        };
        const kernel: KernelModel = {
          id: "k1",
          name: spec.name,
          lastActivity: "now",
          executionState: "idle",
          connections: 0,
        };
        const session: SessionModel = {
          id: "s1",
          path: "n.ipynb",
          name: "n.ipynb",
          kernel,
        };
        return `${session.id}|${session.kernel.name}|${session.kernel.executionState}`;
      },
      expected: "s1|dynrt|idle",
      testTitle: "SessionModel embeds the KernelModel",
    },
    {
      run: async () => {
        const req: CreateSessionRequest = {
          path: "n.ipynb",
          kernelName: "dynrt",
          notebookMetadata: undefined,
        };
        const patch: PatchSessionRequest = {
          path: undefined,
          name: "x",
          kernelName: undefined,
        };
        return `${req.kernelName}|${patch.name}`;
      },
      expected: "dynrt|x",
      testTitle: "CreateSessionRequest / PatchSessionRequest shapes",
    },
    {
      run: async () => {
        const model: ContentModel = {
          path: "n.ipynb",
          content: { Directory: ["a.ipynb"] },
          created: "t",
          lastModified: "t",
        };
        const cp: Checkpoint = {
          id: "c1",
          lastModified: "t",
        };
        if ("Directory" in model.content) {
          return `${model.content.Directory[0]!}|${cp.id}`;
        }
        return "wrong";
      },
      expected: "a.ipynb|c1",
      testTitle: "ContentModel directory + Checkpoint shapes",
    },
    {
      run: async () => {
        const ctx: ExecutionContext = {
          sessionId: "s1",
          notebookMetadata: undefined,
          cellMetadata: undefined,
        };
        const reply = defaultKernelReply();
        return `${ctx.sessionId}|${reply.reply === undefined}|${reply.broadcasts.length === 0}`;
      },
      expected: "s1|true|true",
      testTitle: "ExecutionContext + default KernelReply",
    },
    {
      run: async () => {
        // ports are plain interface values: usable behind one handle (Rust: object-safe trait objects, `Box<dyn ...>`)
        const assertPort = (_p: KernelProvisioner): void => {};
        const p: KernelProvisioner = StubProvisioner.new(["dynrt"]);
        assertPort(p);
        return "ok";
      },
      expected: "ok",
      testTitle: "ports are usable as interface values (Rust: object-safe Box<dyn ...>)",
    },
    {
      run: async () => {
        // KernelChannelBus holds the client->kernel inbox and the kernel->client
        // outgoing queue (Rust: the two mpsc ends)
        const inbox: Message[] = [];
        const bus = new KernelChannelBus(inbox);
        const msg = kernelInfoRequestMsg();
        bus.send(msg);
        const sent = bus.incoming.length === 1;
        const drained = inbox.splice(0).length === 1;
        const outgoingEmpty = bus.outgoing.length === 0;
        return `${sent}|${drained}|${outgoingEmpty}`;
      },
      expected: "true|true|true",
      testTitle: "KernelChannelBus holds the two queue ends (Rust: the two mpsc ends)",
    },
    {
      run: async () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        return await driveViaServerPort(server);
      },
      expected: "dynrt|execute_reply|1",
      testTitle: "composite Server port: openNotebookSession + handle drive any Server (stub streamed once)",
    },
  ];
  const report = new TestReport("domain_server_cases", "jupyter-server domain server: models + composite Server port (src/domain/server/)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
