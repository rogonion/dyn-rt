// Data-driven suite for src/adapters/kernel/mod.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/adapters/kernel.rs: FnKernelProvisioner
// spec/launch + registerOn + full end-to-end flows: DefaultJupyterClient ->
// DefaultJupyterServer -> fn-kernel (leaf) executing an invoke directive.
//
// TS adaptation: the Rust suite routes through the md-uri-router-kernel
// (session kernel `dynrt`); this port keeps @dyn-rt/md-uri-router-kernel out
// of the package's dependencies, so the e2e cases bind the session directly
// to the `fn` kernelspec via FnKernelProvisioner (expected kernel name `fn`
// instead of `dynrt`). `registerOn` itself is covered against a stub
// RouterProvisioner.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { DefaultJupyterServer, emptyNotebook } from "@dyn-rt/jupyter-server";
import type { KernelBackend, KernelSpec, SessionModel } from "@dyn-rt/jupyter-server";
import { mapContainsKey } from "@dyn-rt/reflect";

import { FnKernelProvisioner, FN_SPEC_NAME, FN_URI_PATTERN, registerOn } from "../../src/adapters/kernel/mod.ts";
import type { RouterProvisioner } from "../../src/adapters/kernel/mod.ts";
import { DefaultFnRegistry } from "../../src/adapters/registry.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { cell, errorText, invokeCellAdd, registryWithBasics, registryWithCtxReader, replyStatus, resultText } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** A stub router provisioner capturing registerKernel calls (for registerOn). */
class StubRouterProvisioner implements RouterProvisioner {
  readonly registered: [KernelSpec, () => KernelBackend][] = [];
  registerKernel(spec: KernelSpec, factory: () => KernelBackend): void {
    this.registered.push([spec, factory]);
  }
}

/** Builds a client over an in-process server serving the `fn` spec with `registry` + `ctx`. */
async function e2eClient(registry: DefaultFnRegistry, ctx: FnContext): Promise<{ client: DefaultJupyterClient<LocalTransport>; session: SessionModel }> {
  const provisioner = FnKernelProvisioner.new(registry, ctx);
  const server = DefaultJupyterServer.new(provisioner);
  const client = new DefaultJupyterClient(new LocalTransport(server), "client-session", "tester");
  await client.saveContents("demo.ipynb", { path: "", content: { Notebook: emptyNotebook() }, created: "", lastModified: "" });
  const session = await client.openSession("demo.ipynb", FN_SPEC_NAME);
  return { client, session };
}

/** The execute_result texts of an outcome's outputs. */
function resultTexts(outputs: Message[]): string[] {
  return outputs
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
}

/** The error texts of an outcome's outputs. */
function errorTexts(outputs: Message[]): string[] {
  return outputs
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .flatMap((m) => {
      const text = errorText(m);
      return text === undefined ? [] : [text];
    });
}

test("adapter_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const provisioner = FnKernelProvisioner.new(DefaultFnRegistry.new(), FnContext.new());
        const spec = FnKernelProvisioner.spec();
        const specs = provisioner.listSpecs();
        return `${spec.name}|${specs.length}|${!mapContainsKey(spec.metadata, "uri_patterns")}|${FN_URI_PATTERN}`;
      },
      expected: "fn|1|false|dynrt://fn-kernel/**",
      testTitle: "spec(): name fn + uri_patterns metadata (seeds the router registry)",
    },
    {
      run: async () => {
        const provisioner = FnKernelProvisioner.new(DefaultFnRegistry.new(), FnContext.new());
        const backend = await provisioner.launch(FN_SPEC_NAME, undefined);
        const info = backend.info();
        let unknown = false;
        try {
          await provisioner.launch("other", undefined);
        } catch {
          unknown = true;
        }
        return `${info.implementation}|${unknown}`;
      },
      expected: "fn-kernel|true",
      testTitle: "launch fn ok; unknown spec -> UnknownKernel",
    },
    {
      run: async () => {
        // registerOn registers the fn spec + a factory on the router provisioner
        const stub = new StubRouterProvisioner();
        const registry = registryWithBasics();
        const ctx = FnContext.new();
        registerOn(stub, registry, ctx);
        const [spec, factory] = stub.registered[0]!;
        const backend = factory();
        return `${spec.name}|${stub.registered.length}|${backend.info().implementation}`;
      },
      expected: "fn|1|fn-kernel",
      testTitle: "registerOn wires the fn spec + DefaultFnKernel factory onto a router provisioner",
    },
    {
      run: async () => {
        // END-TO-END: client -> server -> fn leaf executing an invoke directive
        const { client, session } = await e2eClient(registryWithBasics(), FnContext.new());
        const outcome = await client.execute(session.kernel.id, invokeCellAdd(), "cell-1", session.id);
        const status = replyStatus(outcome.reply);
        return `${session.kernel.name}|${status}|${resultTexts(outcome.outputs).join(",")}`;
      },
      expected: "fn|ok|42",
      testTitle: "e2e: cell invoke directive executed by the fn leaf bound to the session -> 42",
    },
    {
      run: async () => {
        // e2e with ctx: set answer=42 via directive, then invoke read_ctx (two executions)
        const { client, session } = await e2eClient(registryWithCtxReader(), FnContext.new());
        const setCell = cell("dynrt://fn-kernel/ctx/set", 'key = "answer"\nvalue = 42\n');
        const out1 = await client.execute(session.kernel.id, setCell, "c1", session.id);
        const invokeCell = cell("dynrt://fn-kernel/invoke", 'fn_name = "read_ctx"\n');
        const out2 = await client.execute(session.kernel.id, invokeCell, "c2", session.id);
        return `${replyStatus(out1.reply)}|${replyStatus(out2.reply)}|${resultTexts(out2.outputs).join(",")}`;
      },
      expected: "ok|ok|42",
      testTitle: "e2e: ctx/set in one cell, invoke read_ctx in the next shares session ctx -> 42",
    },
    {
      run: async () => {
        // e2e error path: unknown fn -> in-band error + error execute_reply
        const { client, session } = await e2eClient(DefaultFnRegistry.new(), FnContext.new());
        const bad = cell("dynrt://fn-kernel/invoke", 'fn_name = "nope"\n');
        const outcome = await client.execute(session.kernel.id, bad, "c1", session.id);
        return `${replyStatus(outcome.reply)}|${errorTexts(outcome.outputs).join(",")}`;
      },
      expected: "error|unknown fn: nope",
      testTitle: "e2e: unknown fn -> UnknownFn error broadcast + error execute_reply (resolution errors are not FnFailed-wrapped)",
    },
  ];
  const report = new TestReport("fn_adapter_cases", "fn-kernel adapters: provisioner + registerOn + e2e through DefaultJupyterServer + DefaultJupyterClient (src/adapters/kernel/mod.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
