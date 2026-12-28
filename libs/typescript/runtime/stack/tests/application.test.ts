// Test suite for the application layer (ADR 0009): tests/application.test.ts
// mirrors libs/rust/runtime/stack/tests/application.rs.
//
// Data-driven suite for src/application.ts (ADR 0004/0009):
// composeDefaultStack / StackBuilder — the default kernel set (dynrt +
// fn + key-router), end-to-end execution through the stack's client (fn
// directive from a shared .ipynb fixture, and a key-router lookup cell),
// and each override seam (withProvisioner / withServer / withClient /
// withFnRegistry / withKeyRegistry).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { DefaultJupyterClient, LocalTransport, clientExecute, clientOpenSession } from "@dyn-rt/jupyter-client";
import type { Client } from "@dyn-rt/jupyter-client";
import { MSG } from "@dyn-rt/jupyter-protocol";
import { DefaultJupyterServer, DefaultKernelManager, InMemoryContentsService, emptyNotebook } from "@dyn-rt/jupyter-server";
import type { Server, SessionModel } from "@dyn-rt/jupyter-server";
import { FnContext, registerOn as registerFnOn } from "@dyn-rt/fn-kernel";
import { DefaultLookupRegistry, HASHMAP_PROCESSOR, LookupKey, ResolvedDirective, registerNew } from "@dyn-rt/key-router-kernel";
import { MdUriRouterKernelProvisioner, ServerKernelRouter } from "@dyn-rt/md-uri-router-kernel";

import { Stack, StackBuilder, composeDefaultStack } from "../src/index.ts";
import { codeCellOf, errorText, lookupCell, manipCodeCellOf, registerBasics, registryWithBasics, replyStatus, resultText } from "./common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

/** Saves an empty notebook and opens a session on the stack's client; returns (client, session). */
async function openDemoSession(stack: Stack): Promise<{ client: Client; session: SessionModel }> {
  const client = stack.client();
  await client.saveContents("demo.ipynb", { path: "", content: { Notebook: emptyNotebook() }, created: "", lastModified: "" });
  const session = await clientOpenSession(client, "demo.ipynb", undefined);
  return { client, session };
}

/** Executes `code` through the stack's client on the demo session and summarizes as `kernel|status|results|error`. */
async function runCell(stack: Stack, code: string): Promise<string> {
  const { client, session } = await openDemoSession(stack);
  const outcome = await clientExecute(client, session.kernel.id, code, "cell-1", session.id);
  const status = replyStatus(outcome.reply) ?? "";
  const results: string[] = outcome.outputs
    .filter((m) => m.envelope.header.msgType === MSG.EXECUTE_RESULT)
    .flatMap((m) => {
      const text = resultText(m);
      return text === undefined ? [] : [text];
    });
  const error =
    outcome.outputs
      .filter((m) => m.envelope.header.msgType === MSG.ERROR)
      .map((m) => errorText(m) ?? "")
      .find((text) => text !== "") ?? "";
  return `${session.kernel.name}|${status}|${results.join(",")}|${error}`;
}

/** Sorted kernelspec names served by the stack's server. */
function specNames(stack: Stack): string {
  const names = stack
    .client()
    .listKernelSpecs()
    .map((s) => s.name);
  names.sort();
  return names.join(",");
}

test("default_stack_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const stack = composeDefaultStack();
        return `${specNames(stack)}|${stack.client().session()}|${stack.client().username()}`;
      },
      expected: "dynrt,fn,key-router|dyn-rt-stack|dyn-rt",
      testTitle: "default stack serves dynrt + fn + key-router specs with the default client identity",
    },
    {
      run: async () => {
        const stack = composeDefaultStack();
        const registry = stack.fnRegistry();
        if (registry === undefined) throw new Error("fn registry handle");
        registerBasics(registry);
        const [, code] = codeCellOf("invoke-add.ipynb");
        return await runCell(stack, code);
      },
      expected: "dynrt|ok|5|",
      testTitle: "e2e: fn_registry handle registers add; fixture invoke-add.ipynb executes through client -> server -> dynrt -> fn -> 5",
    },
    {
      run: async () => {
        const stack = composeDefaultStack();
        const registry = stack.fnRegistry();
        if (registry === undefined) throw new Error("fn registry handle");
        registerBasics(registry);
        const [, code] = codeCellOf("invoke-nested.ipynb");
        return await runCell(stack, code);
      },
      expected: "dynrt|ok|44|",
      testTitle: "e2e: fixture invoke-nested.ipynb (invocation arg double(21)) -> 44",
    },
    {
      run: async () => {
        const stack = composeDefaultStack();
        const registry = stack.fnRegistry();
        if (registry === undefined) throw new Error("fn registry handle");
        registerBasics(registry);
        // key-router lookup cell: hashmap key 42 -> registered add invoke
        const lookups = stack.keyRegistry();
        if (lookups === undefined) throw new Error("key registry handle");
        registerNew(
          lookups,
          HASHMAP_PROCESSOR,
          "answer-ref",
          LookupKey.new(42),
          ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", 'fn_name = "add"\n\n[arguments.a]\ntype = "value"\nvalue = 20\n\n[arguments.b]\ntype = "value"\nvalue = 22\n'),
        );
        return await runCell(stack, lookupCell("42"));
      },
      expected: "dynrt|ok|42|",
      testTitle: "e2e: key_registry handle registers lookup 42; lookup cell routes dynrt -> key-router -> dynrt -> fn -> 42",
    },
    {
      run: async () => {
        // default stack registers the manipulation.* fns on the shared
        // fn registry — a manipulation fixture cell runs end-to-end
        const stack = composeDefaultStack();
        const [, code] = manipCodeCellOf("doc-set-get.ipynb");
        return await runCell(stack, code);
      },
      expected: "dynrt|ok|1,{a:1,b:{c:2}}|",
      testTitle: "e2e: default stack runs a manipulation-kernel fixture cell (doc.set + doc.get via fn-kernel invoke) -> dynrt|ok|1,{a:1,b:{c:2}}",
    },
    {
      run: async () => {
        // fnContext(): the default stack exposes the shared session ctx;
        // a custom provisioner wires its own (None here)
        const stack = composeDefaultStack();
        const ctx = stack.fnContext();
        ctx?.set("k", 1);
        const shared = ctx !== undefined && ctx.get("k") !== undefined;
        const custom = StackBuilder.new().withProvisioner(MdUriRouterKernelProvisioner.new()).build();
        return `${shared}|${custom.fnContext() !== undefined}`;
      },
      expected: "true|false",
      testTitle: "fnContext(): default stack shares the session ctx (set in-program, readable); custom provisioner -> None",
    },
    {
      run: async () => {
        // withProvisioner: take over the kernel set — only fn registered
        const provisioner = MdUriRouterKernelProvisioner.new();
        registerFnOn(provisioner, registryWithBasics(), FnContext.new());
        const stack = StackBuilder.new().withProvisioner(provisioner).build();
        const [, code] = codeCellOf("invoke-add.ipynb");
        return `${specNames(stack)}|${await runCell(stack, code)}`;
      },
      expected: "dynrt,fn|dynrt|ok|5|",
      testTitle: "with_provisioner override: custom provisioner served as-is (no key-router), fn directive still executes",
    },
    {
      run: async () => {
        // withServer: a DefaultJupyterServer with custom sub-parts is driven as-is
        const provisioner = MdUriRouterKernelProvisioner.new();
        registerFnOn(provisioner, registryWithBasics(), FnContext.new());
        const concrete = DefaultJupyterServer.withParts(new InMemoryContentsService(), new DefaultKernelManager(provisioner));
        provisioner.setRouter(ServerKernelRouter.new(concrete.kernels));
        const server: Server = concrete;
        const stack = StackBuilder.new().withServer(server).build();
        const isSameServer = stack.server() === server;
        const [, code] = codeCellOf("invoke-add.ipynb");
        return `${isSameServer}|${specNames(stack)}|${await runCell(stack, code)}`;
      },
      expected: "true|dynrt,fn|dynrt|ok|5|",
      testTitle: "with_server override: custom server (with_parts) is the stack's server and is driven by the auto-built client",
    },
    {
      run: async () => {
        // withClient: a custom client (own identity) replaces the default
        const inner = composeDefaultStack();
        const client: Client = new DefaultJupyterClient(new LocalTransport(inner.server()), "custom-session", "custom-user");
        const stack = StackBuilder.new().withClient(client).build();
        return `${stack.client().session()}|${stack.client().username()}|${specNames(stack)}`;
      },
      expected: "custom-session|custom-user|dynrt,fn,key-router",
      testTitle: "with_client override: custom client identity, default server still composed",
    },
    {
      run: async () => {
        // withFnRegistry / withKeyRegistry: the exact handles are exposed
        const fnRegistry = registryWithBasics();
        const keyRegistry = DefaultLookupRegistry.new();
        const stack = StackBuilder.new().withFnRegistry(fnRegistry).withKeyRegistry(keyRegistry).build();
        const sameFn = stack.fnRegistry() === fnRegistry;
        const sameKey = stack.keyRegistry() === keyRegistry;
        const [, code] = codeCellOf("invoke-add.ipynb");
        return `${sameFn}|${sameKey}|${await runCell(stack, code)}`;
      },
      expected: "true|true|dynrt|ok|5|",
      testTitle: "with_fn_registry/with_key_registry: same handles exposed; default wiring registers fn spec with that registry (invoke executes)",
    },
  ];
  const report = new TestReport("default_stack_cases", "dyn-rt-stack application.ts: composeDefaultStack + StackBuilder overrides (src/application.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
