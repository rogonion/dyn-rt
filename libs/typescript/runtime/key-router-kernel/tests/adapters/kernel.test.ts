// Data-driven suite for src/adapters/kernel/mod.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/adapters/kernel.rs:
// KeyRouterProvisioner spec/launch + registerOn + wireRouter, and full
// end-to-end flows: DefaultJupyterClient -> DefaultJupyterServer ->
// md-uri-router (dynrt) -> key-router-kernel (middleware) -> back to dynrt
// -> fn-kernel (leaf) executing the resolved invoke directive — once with a
// jsonpath key, once with a plain hashmap key.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DefaultJupyterClient, LocalTransport } from "@dyn-rt/jupyter-client";
import { MSG } from "@dyn-rt/jupyter-protocol";
import type { Message } from "@dyn-rt/jupyter-protocol";
import { emptyNotebook } from "@dyn-rt/jupyter-server";
import type { SessionModel } from "@dyn-rt/jupyter-server";
import { MdUriRouterKernelProvisioner, composeLocalServer } from "@dyn-rt/md-uri-router-kernel";
import { DefaultFnRegistry, FnContext } from "@dyn-rt/fn-kernel";
import { registerOn as registerFnOn } from "@dyn-rt/fn-kernel";
import { asMap, scalarString } from "@dyn-rt/reflect";

import { JSONPATH_PROCESSOR, HASHMAP_PROCESSOR, LookupKey, ResolvedDirective } from "../../src/domain/kernel.ts";
import type { LookupRegistry } from "../../src/domain/processor.ts";
import { registerNew } from "../../src/domain/processor.ts";
import { DefaultLookupRegistry } from "../../src/adapters/registry.ts";
import { KEY_ROUTER_SPEC_NAME, KEY_ROUTER_URI_PATTERN, KeyRouterProvisioner, registerOn, wireRouter } from "../../src/adapters/kernel/mod.ts";
import { ADD_INVOKE_BODY, errorText, lookupCell, lookupCellTyped, registryWithBasicsFns, replyStatus, resultText } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Composes the full in-process stack and returns (client, session). */
async function e2eStack(lookups: LookupRegistry): Promise<{ client: DefaultJupyterClient<LocalTransport>; session: SessionModel }> {
  const routerProvisioner = MdUriRouterKernelProvisioner.new();
  const krProvisioner = KeyRouterProvisioner.new(lookups);
  registerOn(routerProvisioner, krProvisioner);
  registerFnOn(routerProvisioner, registryWithBasicsFns(), FnContext.new());
  const server = composeLocalServer(routerProvisioner);
  wireRouter(server.kernels, krProvisioner);
  const client = new DefaultJupyterClient(new LocalTransport(server), "client-session", "tester");
  await client.saveContents("demo.ipynb", { path: "", content: { Notebook: emptyNotebook() }, created: "", lastModified: "" });
  const session = await client.openSession("demo.ipynb");
  return { client, session };
}

/** The execute_result texts of an outcome's outputs. */
function resultTexts(outputs: Message[]): string[] {
  return outputs
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const t = resultText(m);
      return t === undefined ? [] : [t];
    });
}

/** The error texts of an outcome's outputs. */
function errorTexts(outputs: Message[]): string[] {
  return outputs
    .filter((m) => m.envelope.header.msgType === MSG.ERROR)
    .flatMap((m) => {
      const t = errorText(m);
      return t === undefined ? [] : [t];
    });
}

test("adapter_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const provisioner = KeyRouterProvisioner.new(DefaultLookupRegistry.new());
        const spec = KeyRouterProvisioner.spec();
        const specs = provisioner.listSpecs();
        const metadata = asMap(spec.metadata)!;
        return `${spec.name}|${specs.length}|${scalarString(metadata["authority"]) ?? ""}|${KEY_ROUTER_URI_PATTERN}`;
      },
      expected: "key-router|1|key-router-kernel|dynrt://key-router-kernel/**",
      testTitle: "spec(): name key-router + uri_patterns/authority metadata",
    },
    {
      run: async () => {
        const provisioner = KeyRouterProvisioner.new(DefaultLookupRegistry.new());
        const backend = await provisioner.launch(KEY_ROUTER_SPEC_NAME);
        const info = backend.info();
        let unknown = false;
        try {
          await provisioner.launch("other");
        } catch {
          unknown = true;
        }
        return `${info.implementation}|${unknown}`;
      },
      expected: "key-router-kernel|true",
      testTitle: "launch key-router ok; unknown spec -> UnknownKernel",
    },
    {
      run: async () => {
        // registerOn + wireRouter: server lists dynrt + key-router + fn
        const routerProvisioner = MdUriRouterKernelProvisioner.new();
        const lookups: LookupRegistry = DefaultLookupRegistry.new();
        registerNew(lookups, JSONPATH_PROCESSOR, "add-ref", LookupKey.new("$.refs.add"), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY));
        const krProvisioner = KeyRouterProvisioner.new(lookups);
        registerOn(routerProvisioner, krProvisioner);
        registerFnOn(routerProvisioner, DefaultFnRegistry.new(), FnContext.new());
        const server = composeLocalServer(routerProvisioner);
        wireRouter(server.kernels, krProvisioner);
        const names = server.kernels.listSpecs().map((s) => s.name);
        return names.join(",");
      },
      expected: "dynrt,key-router,fn",
      testTitle: "registerOn + wireRouter: server lists dynrt + key-router + fn specs",
    },
    {
      run: async () => {
        // E2E jsonpath: lookup cell '$.refs.add' -> add invoke -> 42
        const lookups: LookupRegistry = DefaultLookupRegistry.new();
        registerNew(lookups, JSONPATH_PROCESSOR, "add-ref", LookupKey.new("$.refs.add"), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY));
        const { client, session } = await await e2eStack(lookups);
        const outcome = await client.execute(session.kernel.id, lookupCellTyped(JSONPATH_PROCESSOR, '"$.refs.add"'), "cell-1", session.id);
        const status = replyStatus(outcome.reply)!;
        return `${session.kernel.name}|${status}|${resultTexts(outcome.outputs).join(",")}`;
      },
      expected: "dynrt|ok|42",
      testTitle: "e2e: jsonpath lookup cell resolves to the add invoke and executes -> 42",
    },
    {
      run: async () => {
        // E2E hashmap: lookup cell with key 42 (no type) -> add invoke -> 42
        const lookups: LookupRegistry = DefaultLookupRegistry.new();
        registerNew(lookups, HASHMAP_PROCESSOR, "answer", LookupKey.new(42), ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY));
        const { client, session } = await await e2eStack(lookups);
        const outcome = await client.execute(session.kernel.id, lookupCell("42"), "cell-1", session.id);
        const status = replyStatus(outcome.reply)!;
        return `${status}|${resultTexts(outcome.outputs).join(",")}`;
      },
      expected: "ok|42",
      testTitle: "e2e: default hashmap lookup with numeric key 42 -> 42",
    },
    {
      run: async () => {
        // E2E error: unknown key -> in-band UnknownReference
        const lookups: LookupRegistry = DefaultLookupRegistry.new();
        const { client, session } = await await e2eStack(lookups);
        const outcome = await client.execute(session.kernel.id, lookupCell('"$.nope"'), "cell-1", session.id);
        const status = replyStatus(outcome.reply)!;
        return `${status}|${errorTexts(outcome.outputs).join(",")}`;
      },
      expected: "error|no reference matches key '$.nope'",
      testTitle: "e2e: unknown lookup key -> error reply with UnknownReference evalue",
    },
  ];
  const report = new TestReport("key_router_adapter_cases", "key-router-kernel adapters: provisioner + registerOn + wireRouter + e2e (src/adapters/kernel/mod.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
