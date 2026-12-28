// Data-driven suite for src/adapters/directives.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/adapters/directives.rs: the
// typed lookup-directive builders — LookupPayload round-trips in
// toml/json/yaml, fromCell, the toLookupRequest bridge into the domain
// resolve path, ResolvedDirective fence builders, and error cases.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";

import { HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, ResolvedDirective } from "../../src/domain/kernel.ts";
import { resolveLookup } from "../../src/domain/lookup.ts";
import { KeyRouterError } from "../../src/error.ts";
import { LookupPayload, lookupOf, lookupUri } from "../../src/adapters/directives.ts";
import { lookupCellTyped, registryWithJsonpathRef } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

test("typed_builder_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        // toml round-trip: typed -> directive -> typed (hashmap number key)
        const payload = LookupPayload.hashmap(42);
        const directive = payload.toDirective("toml");
        if (uriToUriString(directive.uri) !== "dynrt://key-router-kernel/lookup") {
          throw new Error("unexpected uri");
        }
        const back = LookupPayload.fromDirective(directive);
        return `${back.equals(payload)}|${directive.body!.includes("key = 42")}`;
      },
      expected: "true|true",
      testTitle: "hashmap payload toml round-trip (typed -> directive -> typed)",
    },
    {
      run: async () => {
        // jsonpath payload: json + yaml round-trips equal the toml one
        const payload = LookupPayload.jsonpath("$.refs.add");
        if (payload.processor() !== JSONPATH_PROCESSOR) {
          throw new Error("unexpected processor");
        }
        let same = true;
        for (const format of ["toml", "json", "yaml"]) {
          const directive = payload.toDirective(format);
          same = same && LookupPayload.fromDirective(directive).equals(payload);
        }
        return `${same}`;
      },
      expected: "true",
      testTitle: "jsonpath payload round-trips in toml/json/yaml",
    },
    {
      run: async () => {
        const payload = LookupPayload.jsonpath("$.refs.add");
        const fence = payload.toFence("toml");
        return `${fence.startsWith("```toml dynrt://key-router-kernel/lookup\n")}|${fence.includes('type = "jsonpath"') && fence.includes('key = "$.refs.add"')}`;
      },
      expected: "true|true",
      testTitle: "toFence renders the spaced fence with type + key",
    },
    {
      run: async () => {
        // fromCell + lookupOf read the typed payload out of a cell
        const code = lookupCellTyped("jsonpath", '"$.refs.add"');
        const payload = LookupPayload.fromCell(code)!;
        const set = extract(code);
        const viaSet = lookupOf(set)!;
        // Rust formats the serde_json key with Display (JSON): "$.refs.add"
        return `${payload.equals(viaSet)}|${payload.processorType!}|${JSON.stringify(payload.key)}`;
      },
      expected: 'true|jsonpath|"$.refs.add"',
      testTitle: "fromCell / lookupOf extract the typed payload from a parsed cell",
    },
    {
      run: async () => {
        // toLookupRequest bridges into the domain resolve path
        const payload = LookupPayload.jsonpath("$.refs.add");
        const request = payload.toLookupRequest();
        const registry = registryWithJsonpathRef();
        const directive = payload.toDirective("toml");
        const resolved = resolveLookup(directive, registry);
        return `${request.processorType}|${request.key.stableString()}|${resolved.uri}`;
      },
      expected: "jsonpath|$.refs.add|dynrt://fn-kernel/invoke",
      testTitle: "toLookupRequest + domain resolveLookup resolves to the registered directive",
    },
    {
      run: async () => {
        // hashmap default: no type field serialized
        const payload = LookupPayload.hashmap("greeting");
        if (payload.processor() !== HASHMAP_PROCESSOR) {
          throw new Error("unexpected processor");
        }
        const directive = payload.toDirective("toml");
        const body = directive.body!;
        return `${!body.includes("type")}|${body.includes('key = "greeting"')}`;
      },
      expected: "true|true",
      testTitle: "hashmap payload omits the type field (default processor)",
    },
    {
      run: async () => {
        // ResolvedDirective (inject side) builds a directive / fence
        const resolved = ResolvedDirective.new("toml", "dynrt://fn-kernel/invoke", 'fn_name = "add"\n');
        const directive = resolved.toDirective();
        const fence = resolved.toFence();
        return `${uriToUriString(directive.uri)}|${fence.includes("```toml dynrt://fn-kernel/invoke")}`;
      },
      expected: "dynrt://fn-kernel/invoke|true",
      testTitle: "ResolvedDirective.toDirective/toFence build the injected fence",
    },
    {
      run: async () => {
        // error: foreign directive -> Payload error
        const foreign = extract('```toml dynrt://fn-kernel/invoke\nfn_name = "add"\n```\n');
        let contains = false;
        try {
          LookupPayload.fromDirective(foreign.asSlice()[0]!);
        } catch (err) {
          contains = err instanceof KeyRouterError && err.message.includes("not a lookup directive");
        }
        return `${contains}`;
      },
      expected: "true",
      testTitle: "fromDirective errors (Payload) on a non-lookup directive",
    },
    {
      run: async () => uriToUriString(lookupUri()),
      expected: "dynrt://key-router-kernel/lookup",
      testTitle: "lookupUri helper",
    },
  ];
  const report = new TestReport("key_router_typed_directive_cases", "key-router-kernel adapters: typed lookup directive builders (src/adapters/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
