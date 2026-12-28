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
  run: () => string;
  expected: string;
}

function serverWithNotebook(path: string): DefaultSessionManager<InMemoryContentsService, DefaultKernelManager> {
  const contents = new InMemoryContentsService();
  const codec = new JsonNotebookCodec();
  const notebook = codec.fromJson(testdata("kitchen-sink.ipynb"));
  const model: ContentModel = {
    path,
    content: { Notebook: notebook },
    created: "",
    lastModified: "",
  };
  contents.save(path, model);
  const kernels = new DefaultKernelManager(StubProvisioner.new(["dynrt"]));
  return new DefaultSessionManager(contents, kernels);
}

test("session_cases", () => {
  const testData: SessionCase[] = [
    {
      run: () => {
        const sm = serverWithNotebook("nb.ipynb");
        const session = sm.createOrGet({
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
      run: () => {
        const sm = serverWithNotebook("nb.ipynb");
        const req: CreateSessionRequest = {
          path: "nb.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        };
        const a = sm.createOrGet(req);
        const b = sm.createOrGet({ ...req });
        return `${a.id === b.id}|${sm.list().length}`;
      },
      expected: "true|1",
      testTitle: "create_or_get is idempotent per path",
    },
    {
      run: () => {
        const sm = serverWithNotebook("nb.ipynb");
        const session = sm.createOrGet({
          path: "nb.ipynb",
          kernelName: "dynrt",
          notebookMetadata: undefined,
        });
        const patch: PatchSessionRequest = {
          path: undefined,
          name: "renamed.ipynb",
          kernelName: undefined,
        };
        const updated = sm.update(session.id, patch);
        return updated.name;
      },
      expected: "renamed.ipynb",
      testTitle: "update patches the session name",
    },
    {
      run: () => {
        const sm = serverWithNotebook("nb.ipynb");
        const session = sm.createOrGet({
          path: "nb.ipynb",
          kernelName: undefined,
          notebookMetadata: undefined,
        });
        const kernelId = session.kernel.id;
        sm.deleteSession(session.id);
        return `${!okOf(() => sm.getSession(session.id))}|${kernelId.startsWith("msg-")}`;
      },
      expected: "true|true",
      testTitle: "delete removes the session (and shuts the kernel down)",
    },
    {
      run: () => {
        // no kernelspec metadata -> default kernel name
        const contents = new InMemoryContentsService();
        contents.save("plain.ipynb", {
          path: "plain.ipynb",
          content: { Notebook: emptyNotebook() },
          created: "",
          lastModified: "",
        });
        const kernels = new DefaultKernelManager(StubProvisioner.new(["dynrt"]));
        const sm = new DefaultSessionManager(contents, kernels);
        const s = sm.createOrGet({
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
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
