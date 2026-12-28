// Data-driven suite for src/adapters/server/contents.ts (ADR 0004/0009), port
// of libs/rust/runtime/jupyter-server/tests/adapters/contents.rs: the
// in-memory ContentsService — save/get/create/rename/delete/checkpoints.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { JsonNotebookCodec, nb, validateNotebook } from "@dyn-rt/jupyter-protocol";
import { mapContainsKey } from "@dyn-rt/reflect";
import { InMemoryContentsService, emptyNotebook } from "../../src/index.ts";
import type { ContentModel } from "../../src/index.ts";
import { errorMessageOf, okOf, testdata } from "../common.ts";

interface ContentsCase {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Small helper so the round-trip case can render the content compactly (Rust `content_debug_len`). */
function contentDebugLen(model: ContentModel): number {
  if ("Notebook" in model.content) return model.content.Notebook.cellCount();
  if ("Text" in model.content) return model.content.Text.length;
  return model.content.Directory.length;
}

test("contents_cases", async () => {
  const testData: ContentsCase[] = [
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        const nbk = emptyNotebook();
        const model: ContentModel = {
          path: "a.ipynb",
          content: { Notebook: nbk },
          created: "",
          lastModified: "",
        };
        await svc.save("a.ipynb", model);
        const got = await svc.get("a.ipynb", true);
        return `${got.path}|${contentDebugLen(got)}`;
      },
      expected: "a.ipynb|0",
      testTitle: "save then get round-trips the notebook",
    },
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        return await await errorMessageOf(async () => await svc.get("missing.ipynb", true));
      },
      expected: "contents path not found: missing.ipynb",
      testTitle: "get on a missing path is NotFound",
    },
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        const model = await svc.createUntitled("", "ipynb", "notebook");
        const content = model.content;
        const ok = "Notebook" in content ? await okOf(async () => validateNotebook(content.Notebook)) : false;
        return `${model.path}|${ok}`;
      },
      expected: "untitled.ipynb|true",
      testTitle: "create_untitled ipynb yields a valid empty notebook",
    },
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        const codec = new JsonNotebookCodec();
        const notebook = codec.fromJson(testdata("minimal.ipynb"));
        await svc.save("n.ipynb", {
          path: "n.ipynb",
          content: { Notebook: notebook },
          created: "",
          lastModified: "",
        });
        const renamed = await svc.rename("n.ipynb", "m.ipynb");
        const oldGone = !(await await okOf(async () => svc.get("n.ipynb", true)));
        const got = await svc.get("m.ipynb", true);
        const cells = "Notebook" in got.content ? got.content.Notebook.cellCount() : 0;
        return `${renamed.path}|${oldGone}|${cells}`;
      },
      expected: "m.ipynb|true|1",
      testTitle: "rename moves the entry; fixture loads with 1 cell",
    },
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        await svc.save("x.txt", {
          path: "x.txt",
          content: { Text: "hello" },
          created: "",
          lastModified: "",
        });
        const cp = await svc.createCheckpoint("x.txt");
        // mutate, then restore
        await svc.save("x.txt", {
          path: "x.txt",
          content: { Text: "changed" },
          created: "",
          lastModified: "",
        });
        await svc.restoreCheckpoint("x.txt", cp.id);
        const got = await svc.get("x.txt", true);
        if ("Text" in got.content) return got.content.Text;
        return "not text";
      },
      expected: "hello",
      testTitle: "checkpoint/restore returns the snapshot",
    },
    {
      run: async () => {
        const svc = new InMemoryContentsService();
        await svc.save("d.txt", {
          path: "d.txt",
          content: { Text: "x" },
          created: "",
          lastModified: "",
        });
        await svc.delete("d.txt");
        return `${!(await await okOf(async () => svc.get("d.txt", true)))}`;
      },
      expected: "true",
      testTitle: "delete removes the path",
    },
    {
      run: async () => {
        const notebook = emptyNotebook();
        return `${mapContainsKey(notebook.map(), nb.CELLS)}`;
      },
      expected: "true",
      testTitle: "empty_notebook has a cells sequence",
    },
  ];
  const report = new TestReport("contents_cases", "jupyter-server adapters contents: InMemoryContentsService (src/adapters/server/contents.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
