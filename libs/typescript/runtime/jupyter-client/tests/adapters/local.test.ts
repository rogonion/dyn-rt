// Data-driven suite for src/adapters/client/local.ts (ADR 0004/0009),
// port of libs/rust/runtime/jupyter-client/tests/adapters/local.rs:
// the LocalTransport — port-method coverage against the composed server.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec } from "@dyn-rt/jupyter-protocol";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { ContentModel } from "@dyn-rt/jupyter-server";
import { LocalTransport } from "../../src/index.ts";
import { StubProvisioner, errorMessageOf, okOf, testdata } from "../common.ts";

interface LocalCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

test("local_transport_cases", async () => {
  const testData: LocalCase[] = [
    {
      run: async () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new LocalTransport(server);
        const untitled = await t.createUntitled("", "ipynb", "notebook");
        return `${untitled.path}|${"Notebook" in untitled.content}`;
      },
      expected: "untitled.ipynb|true",
      testTitle: "create_untitled via transport",
    },
    {
      run: async () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new LocalTransport(server);
        const codec = new JsonNotebookCodec();
        const nb = codec.fromJson(testdata("minimal.ipynb"));
        await t.saveContents("m.ipynb", {
          path: "m.ipynb",
          content: { Notebook: nb },
          created: "",
          lastModified: "",
        } satisfies ContentModel);
        const renamed = await t.renameContents("m.ipynb", "m2.ipynb");
        return `${renamed.path}|${!await okOf(() => t.getContents("m.ipynb", true))}`;
      },
      expected: "m2.ipynb|true",
      testTitle: "save/rename/get via transport",
    },
    {
      run: async () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new LocalTransport(server);
        const s = await errorMessageOf(() =>
          t.createSession({
            path: "x.ipynb",
            kernelName: "dynrt",
            notebookMetadata: undefined,
          }),
        );
        return `${s.includes("contents path not found")}`;
      },
      expected: "true",
      testTitle: "session for a missing notebook errors with the contents error",
    },
    {
      run: async () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new LocalTransport(server);
        const k = await t.startKernel("dynrt");
        const _bus = await t.connect(k.id);
        const kernels = await t.listKernels();
        return `${k.name}|${kernels.length}|${kernels[0]!.connections}`;
      },
      expected: "dynrt|1|1",
      testTitle: "start_kernel + connect via transport (connection counted)",
    },
  ];
  const report = new TestReport("local_transport_cases", "jupyter-client adapter local: ClientTransport over DefaultJupyterServer (src/adapters/client/local.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
