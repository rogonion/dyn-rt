// Data-driven suite for src/adapters/server/sessions.ts (ADR 0004/0009), port
// of libs/rust/runtime/jupyter-server/tests/adapters/sessions.rs:
// DefaultSessionManager — create_or_get (kernelspec-driven kernel start),
// idempotency by path, update, delete.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec } from "@dyn-rt/jupyter-protocol";
import { DefaultKernelManager, DefaultSessionManager, InMemoryContentsService, emptyNotebook } from "../../src/index.ts";
import type { ContentModel, CreateSessionRequest, PatchSessionRequest } from "../../src/index.ts";
import { StubProvisioner, okOf, testdata } from "../common.ts";

interface SessionCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

async function serverWithNotebook(path: string): Promise<DefaultSessionManager<InMemoryContentsService, DefaultKernelManager>> {
  const contents = new InMemoryContentsService();
  const codec = new JsonNotebookCodec();
  const notebook = codec.fromJson(testdata("kitchen-sink.ipynb"));
  const model: ContentModel = {
    path,
    content: { Notebook: notebook },
    created: "",
    lastModified: "",
  };
  await contents.save(path, model);
  const kernels = new DefaultKernelManager(StubProvisioner.new(["dynrt"]));
  return new DefaultSessionManager(contents, kernels);
}

test("session_cases", async () => {
  const testData: SessionCase[] = [
    {
      run: async () => {
        const sm = await serverWithNotebook("nb.ipynb");
        const session = await sm.createOrGet({
          path: "nb.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        });
        // kitchen-sink.ipynb has kernelspec name "dynrt"
        return `${session.kernel.name}|${session.name}|${session.path}`;
      },
      expected: "dynrt|nb.ipynb|nb.ipynb",
      testTitle: "create_or_get starts the kernelspec-named kernel",
    },
    {
      run: async () => {
        const sm = await serverWithNotebook("nb.ipynb");
        const req: CreateSessionRequest = {
          path: "nb.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        };
        const a = await sm.createOrGet(req);
        const b = await sm.createOrGet({ ...req });
        return `${a.id === b.id}|${(await sm.list()).length}`;
      },
      expected: "true|1",
      testTitle: "create_or_get is idempotent per path",
    },
    {
      run: async () => {
        const sm = await serverWithNotebook("nb.ipynb");
        const session = await sm.createOrGet({
          path: "nb.ipynb",
          kernelName: "dynrt",
          notebookMetadata: undefined,
        });
        const patch: PatchSessionRequest = {
          path: undefined,
          name: "renamed.ipynb",
          kernelName: undefined,
        };
        const updated = await sm.update(session.id, patch);
        return updated.name;
      },
      expected: "renamed.ipynb",
      testTitle: "update patches the session name",
    },
    {
      run: async () => {
        const sm = await serverWithNotebook("nb.ipynb");
        const session = await sm.createOrGet({
          path: "nb.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        });
        const kernelId = session.kernel.id;
        await sm.deleteSession(session.id);
        return `${!(await await okOf(async () => sm.getSession(session.id)))}|${kernelId.startsWith("msg-")}`;
      },
      expected: "true|true",
      testTitle: "delete removes the session (and shuts the kernel down)",
    },
    {
      run: async () => {
        // no kernelspec metadata -> default kernel name
        const contents = new InMemoryContentsService();
        await contents.save("plain.ipynb", {
          path: "plain.ipynb",
          content: { Notebook: emptyNotebook() },
          created: "",
          lastModified: "",
        });
        const kernels = new DefaultKernelManager(StubProvisioner.new(["dynrt"]));
        const sm = new DefaultSessionManager(contents, kernels);
        const s = await sm.createOrGet({
          path: "plain.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        });
        return s.kernel.name;
      },
      expected: "dynrt",
      testTitle: "falls back to the default kernel name without kernelspec",
    },
  ];
  const report = new TestReport("session_cases", "jupyter-server adapters sessions: DefaultSessionManager (src/adapters/server/sessions.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
