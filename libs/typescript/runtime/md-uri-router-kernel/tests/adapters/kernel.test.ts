// Data-driven suite for src/adapters/kernel/mod.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/md-uri-router-kernel/tests/adapters/kernel.rs: the
// ServerKernelRouter + MdUriRouterKernelProvisioner (registry seeding from
// spec metadata), and a full end-to-end flow — DefaultJupyterClient ->
// DefaultJupyterServer -> DefaultMdUriRouterKernel (proxy) -> downstream
// server kernel (echo) — proving proxied kernels are ordinary server kernels
// and that a uri-pattern-registered spec is routed by the first directive's
// URI alone.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { JsonNotebookCodec } from "@dyn-rt/jupyter-protocol";
import type { ContentModel, KernelSpec } from "@dyn-rt/jupyter-server";
import type { Uri } from "@dyn-rt/uri";
import { parse } from "@dyn-rt/uri";

import { MdUriRouterKernelProvisioner, composeLocalServer } from "../../src/adapters/kernel/mod.ts";
import { EchoKernel, codeCellOf, contentStr, debugOption, debugVec, kindOf, mdUriRouterKernelFixture } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/**
 * The provisioner serving the `dynrt` router spec plus the `echo`
 * downstream spec whose metadata declares `uri_patterns = ["dynrt://echo/**"]`
 * (this also seeds the shared registry).
 */
function provisioner(): MdUriRouterKernelProvisioner {
  const p = new MdUriRouterKernelProvisioner();
  const spec: KernelSpec = {
    name: "echo",
    displayName: "Echo",
    language: "echo",
    metadata: {
      uri_patterns: ["dynrt://echo/**"],
      formats: ["toml"],
    },
  };
  p.registerKernel(spec, () => new EchoKernel());
  return p;
}

async function clientWithNotebook(fixture: string, path: string): Promise<DefaultJupyterClient<LocalTransport>> {
  const server = composeLocalServer(provisioner());
  const transport = new LocalTransport(server);
  const client = new DefaultJupyterClient(transport, "client-session", "tester");
  const codec = new JsonNotebookCodec();
  const nb = codec.fromJson(mdUriRouterKernelFixture(fixture));
  const model: ContentModel = {
    path,
    content: { Notebook: nb },
    created: "",
    lastModified: "",
  };
  await await client.saveContents(path, model);
  return client;
}

/** Runs `fn`, returning the error's Display string on throw (`unwrap_or_else(|| "no error")`). */
async function errOf(fn: () => Promise<unknown> | unknown): Promise<string> {
  try {
    await fn();
    return "no error";
  } catch (err) {
    return err instanceof Error ? err.message : String(err);
  }
}

test("provisioner_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const specs = provisioner().listSpecs();
        return debugVec(specs.map((s) => s.name));
      },
      expected: '["dynrt", "echo"]',
      testTitle: "list_specs exposes the dynrt router spec plus registered downstream specs",
    },
    {
      run: async () => {
        const p = provisioner();
        const registry = p.registry();
        const reference = parse("dynrt://echo/run?op=run");
        if (!("Absolute" in reference)) throw new Error("absolute");
        const uri: Uri = reference.Absolute;
        return `find=${debugOption(registry.find(uri, "toml") ?? undefined)} len=${registry.len()}`;
      },
      expected: 'find=Some("echo") len=1',
      testTitle: "register_kernel seeds the shared registry from spec uri_patterns/formats metadata",
    },
    {
      run: async () => await errOf(() => provisioner().launch("python3", undefined)),
      expected: "unknown kernel: python3",
      testTitle: "launch rejects an unknown spec",
    },
    {
      run: async () => await errOf(() => provisioner().launch("dynrt", undefined)),
      expected: "server adapter failed: md-uri-router-kernel provisioner has no router wired (use compose_local_server)",
      testTitle: "launching the dynrt spec without a wired router errors clearly",
    },
    {
      run: async () => {
        const backend = await provisioner().launch("echo", undefined);
        return backend.info().implementation;
      },
      expected: "echo-kernel",
      testTitle: "launch of a registered downstream spec returns its KernelBackend directly",
    },
    {
      run: async () => {
        const p = new MdUriRouterKernelProvisioner();
        const spec: KernelSpec = {
          name: "bad",
          displayName: "Bad",
          language: "bad",
          metadata: { uri_patterns: ["1bad://x"] },
        };
        return await errOf(() => p.registerKernel(spec, () => new EchoKernel()));
      },
      expected: 'invalid uri pattern "1bad://x": invalid pattern scheme (expected scheme or \'*\'): "1bad://x"',
      testTitle: "register_kernel with an invalid uri_pattern fails with InvalidPattern",
    },
  ];
  const report = new TestReport("provisioner_cases", "md-uri-router-kernel adapters kernel: provisioner specs/launch/registry seeding (src/adapters/kernel/mod.ts)");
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
        const client = await clientWithNotebook("echo-by-uri.ipynb", "demo.ipynb");
        const session = await client.openSession("demo.ipynb", undefined);
        const [cellId, code] = codeCellOf("echo-by-uri.ipynb");
        await client.execute(session.kernel.id, code, cellId, session.id);
        // the downstream kernel is a normal server kernel: visible in /api/kernels
        const kernels = await client.listKernels();
        const names = kernels.map((k) => k.name).sort();
        return `${session.kernel.name}|${names.join(",")}`;
      },
      expected: "dynrt|dynrt,echo",
      testTitle: "client executes a uri-directive cell: the router proxies to the echo server kernel, which appears in the kernel list",
    },
    {
      run: async () => {
        const client = await clientWithNotebook("echo-by-uri.ipynb", "demo.ipynb");
        const session = await client.openSession("demo.ipynb", undefined);
        const [cellId, code] = codeCellOf("echo-by-uri.ipynb");
        const outcome = await client.execute(session.kernel.id, code, cellId, session.id);
        const kinds = outcome.outputs.map(kindOf).sort();
        const stream = outcome.outputs.find((m) => kindOf(m) === "iopub:stream");
        const streamText = stream !== undefined ? contentStr(stream, "text") : "";
        // the chain carries the random instance id — check shape, not value
        const streamOk = streamText.startsWith('echo sees: payload = "hello echo" | stamps=1 chains=[') && streamText.endsWith("]\n");
        return `${debugVec(kinds)}|${kindOf(outcome.reply)}|${contentStr(outcome.reply, "status")}|stream_ok=${streamOk}`;
      },
      expected: '["iopub:status", "iopub:status", "iopub:stream"]|shell:execute_reply|ok|stream_ok=true',
      testTitle: "end-to-end: routed by uri pattern; echo reads the stamped directive from the forwarded cell",
    },
  ];
  const report = new TestReport("end_to_end_cases", "md-uri-router-kernel adapters kernel: DefaultJupyterClient -> DefaultJupyterServer -> router -> echo (src/adapters/kernel/mod.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
