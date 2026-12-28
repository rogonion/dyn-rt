// Data-driven suite for src/adapters/client/inprocess.ts (ADR 0004/0009),
// port of libs/rust/runtime/jupyter-client/tests/adapters/inprocess.rs:
// the InProcessTransport — port-method coverage against the composed server.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec } from "@dyn-rt/jupyter-protocol";
import { DefaultJupyterServer } from "@dyn-rt/jupyter-server";
import type { ContentModel } from "@dyn-rt/jupyter-server";
import { InProcessTransport } from "../../src/index.ts";
import { StubProvisioner, errorMessageOf, okOf, testdata } from "../common.ts";

interface InprocessCase {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("inprocess_transport_cases", () => {
  const testData: InprocessCase[] = [
    {
      run: () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new InProcessTransport(server);
        const untitled = t.createUntitled("", "ipynb", "notebook");
        return `${untitled.path}|${"Notebook" in untitled.content}`;
      },
      expected: "untitled.ipynb|true",
      testTitle: "create_untitled via transport",
    },
    {
      run: () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new InProcessTransport(server);
        const codec = new JsonNotebookCodec();
        const nb = codec.fromJson(testdata("minimal.ipynb"));
        t.saveContents("m.ipynb", {
          path: "m.ipynb",
          content: { Notebook: nb },
          created: "",
          lastModified: "",
        } satisfies ContentModel);
        const renamed = t.renameContents("m.ipynb", "m2.ipynb");
        return `${renamed.path}|${!okOf(() => t.getContents("m.ipynb", true))}`;
      },
      expected: "m2.ipynb|true",
      testTitle: "save/rename/get via transport",
    },
    {
      run: () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new InProcessTransport(server);
        const s = errorMessageOf(() =>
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
      run: () => {
        const server = DefaultJupyterServer.new(StubProvisioner.new(["dynrt"]));
        const t = new InProcessTransport(server);
        const k = t.startKernel("dynrt");
        const _bus = t.connect(k.id);
        const kernels = t.listKernels();
        return `${k.name}|${kernels.length}|${kernels[0]!.connections}`;
      },
      expected: "dynrt|1|1",
      testTitle: "start_kernel + connect via transport (connection counted)",
    },
  ];
  const report = new TestReport("inprocess_transport_cases", "jupyter-client adapter inprocess: ClientTransport over DefaultJupyterServer (src/adapters/client/inprocess.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
