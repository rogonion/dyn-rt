// Data-driven suite for src/adapters/client/default_client.ts (ADR 0004/0009),
// port of libs/rust/runtime/jupyter-client/tests/adapters/default_client.rs:
// DefaultJupyterClient high-level calls over the local transport.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec, MSG, channelAsStr } from "@dyn-rt/jupyter-protocol";
import { stableString } from "@dyn-rt/reflect";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { ContentModel } from "@dyn-rt/jupyter-server";
import type { Client } from "../../src/index.ts";
import { DefaultJupyterClient, LocalTransport, clientExecute, clientOpenSession } from "../../src/index.ts";
import { StubProvisioner, debugVec, testdata } from "../common.ts";

/**
 * Drives a client through the COMPOSITE `Client` port only — proving any
 * `Client` gets the high-level flows (open_session + execute).
 */
async function driveViaClientPort(client: Client): Promise<string> {
  const session = await clientOpenSession(client, "demo.ipynb");
  const outcome = await clientExecute(client, session.kernel.id, "# hi", "cell-1", session.id);
  return `${session.kernel.name}|${outcome.reply.envelope.header.msgType}|${outcome.outputs.filter((m) => m.envelope.header.msgType === MSG.STREAM).length}`;
}

interface ClientCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

async function clientWithNotebook(): Promise<DefaultJupyterClient<LocalTransport>> {
  const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
  const transport = new LocalTransport(server);
  const client = new DefaultJupyterClient(transport, "client-session", "tester");
  const codec = new JsonNotebookCodec();
  const nb = codec.fromJson(testdata("kitchen-sink.ipynb"));
  await client.saveContents("demo.ipynb", {
    path: "demo.ipynb",
    content: { Notebook: nb },
    created: "",
    lastModified: "",
  } satisfies ContentModel);
  return client;
}

test("client_cases", async () => {
  const testData: ClientCase[] = [
    {
      run: async () => {
        const client = await clientWithNotebook();
        const session = await client.openSession("demo.ipynb");
        return `${session.kernel.name}|${session.path}|${(await client.listSessions()).length}`;
      },
      expected: "dynrt|demo.ipynb|1",
      testTitle: "open_session starts the kernelspec kernel and lists the session",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        const session = await client.openSession("demo.ipynb");
        const info = await client.kernelInfo(session.kernel.id);
        return `${info.envelope.header.msgType}|${stableString(info.envelope.content).includes("stub-kernel")}`;
      },
      expected: "kernel_info_reply|true",
      testTitle: "kernel_info over direct dispatch",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        const session = await client.openSession("demo.ipynb");
        const outcome = await client.execute(session.kernel.id, "# hello\n", "code-0002", session.id);
        const kinds: string[] = outcome.outputs.map((m) => `${channelAsStr(m.channel)}:${m.envelope.header.msgType}`);
        return `${debugVec(kinds)}|${outcome.reply.envelope.header.msgType}|${outcome.reply.envelope.parentHeader !== null}`;
      },
      expected: '["iopub:status", "iopub:stream", "iopub:status"]|execute_reply|true',
      testTitle: "execute over a channel: busy/stream/idle broadcasts + execute_reply",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        const model = await client.getContents("demo.ipynb", true);
        if ("Notebook" in model.content) return `${model.content.Notebook.cellCount()}`;
        return "not notebook";
      },
      expected: "3",
      testTitle: "get_contents reads back the saved notebook",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        await client.checkpoint("demo.ipynb");
        const specs = client.kernelSpecs();
        return `${specs.length}|${specs[0]!.name}`;
      },
      expected: "1|dynrt",
      testTitle: "checkpoint + kernel_specs through the client",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        const session = await client.openSession("demo.ipynb");
        const kernelId = session.kernel.id;
        await client.interrupt(kernelId);
        await client.shutdown(kernelId);
        return `${(await client.listKernels()).length === 0}`;
      },
      expected: "true",
      testTitle: "interrupt + shutdown kernel through the client",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        const session = await client.openSession("demo.ipynb");
        await client.closeSession(session.id);
        return `${(await client.listSessions()).length === 0}|${MSG.EXECUTE_REQUEST}`;
      },
      expected: "true|execute_request",
      testTitle: "close_session removes the session",
    },
    {
      run: async () => {
        const client = await clientWithNotebook();
        return driveViaClientPort(client);
      },
      expected: "dynrt|execute_reply|1",
      testTitle: "composite Client port: open_session + execute drive any C: Client (stub kernel streamed once)",
    },
  ];
  const report = new TestReport("client_cases", "jupyter-client application client: DefaultJupyterClient over LocalTransport (src/adapters/client/default_client.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
