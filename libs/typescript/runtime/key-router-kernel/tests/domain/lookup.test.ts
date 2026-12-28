// Data-driven suite for src/domain/lookup.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/key-router-kernel/tests/domain/lookup.rs:
// find/is/parse of the lookup directive (any-value key + optional processor
// type), resolve against the registry, and AST injection of the resolved
// directive as a new un-stamped fence.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { MicromarkParser, parse as parseMarkdown, render as renderMarkdown } from "@dyn-rt/markdown";
import { extract } from "@dyn-rt/md-directive";
import { uriToUriString } from "@dyn-rt/uri";

import { JSONPATH_PROCESSOR } from "../../src/domain/kernel.ts";
import { findLookupDirective, injectDirective, isLookup, parseLookup, resolveLookup } from "../../src/domain/lookup.ts";
import { KeyRouterError } from "../../src/error.ts";
import { cell, lookupCell, lookupCellTyped, registryWithHashmapKey, registryWithJsonpathRef } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => Promise<string>;
  expected: string;
}

test("lookup_cases", async () => {
  const testData: Case[] = [
    {
      run: async () => {
        const set = extract(lookupCellTyped(JSONPATH_PROCESSOR, '"$.refs.add"'));
        const found = findLookupDirective(set)!;
        return `${uriToUriString(found.uri)}|${isLookup(found)}`;
      },
      expected: "dynrt://key-router-kernel/lookup|true",
      testTitle: "findLookupDirective finds the key-router-kernel directive; isLookup true for /lookup",
    },
    {
      run: async () => {
        const set = extract(cell("dynrt://fn-kernel/invoke", 'fn_name = "add"\n'));
        const found = findLookupDirective(set);
        const other = set.asSlice()[0]!;
        return `${found === undefined}|${isLookup(other)}`;
      },
      expected: "true|false",
      testTitle: "no key-router directive -> find returns undefined; other authority is not the lookup op",
    },
    {
      run: async () => {
        const set = extract(cell("dynrt://key-router-kernel/other", "key = 1\n"));
        const found = findLookupDirective(set)!;
        return `${isLookup(found)}`;
      },
      expected: "false",
      testTitle: "authority matches but path is not /lookup -> isLookup false (unknown op)",
    },
    {
      run: async () => {
        // parse: default type is hashmap; key can be a number
        const set = extract(lookupCell("42"));
        const found = findLookupDirective(set)!;
        const req = parseLookup(found);
        return `${req.processorType}|${req.key.stableString()}`;
      },
      expected: "hashmap|42",
      testTitle: "parseLookup: type defaults to hashmap; numeric key parses to LookupKey(42)",
    },
    {
      run: async () => {
        const set = extract(lookupCellTyped(JSONPATH_PROCESSOR, '"$.refs.add"'));
        const found = findLookupDirective(set)!;
        const req = parseLookup(found);
        return `${req.processorType}|${req.key.stableString()}`;
      },
      expected: "jsonpath|$.refs.add",
      testTitle: "parseLookup: explicit type=jsonpath with a string key",
    },
    {
      run: async () => {
        const set = extract(cell("dynrt://key-router-kernel/lookup", "type = 42\n"));
        const found = findLookupDirective(set)!;
        try {
          parseLookup(found);
          return "ok";
        } catch (err) {
          return `err|${err instanceof KeyRouterError ? err.message : String(err)}`;
        }
      },
      expected: "err|lookup parse error: lookup payload lacks a key",
      testTitle: "missing key -> LookupParse error",
    },
    {
      run: async () => {
        // resolve via jsonpath processor
        const set = extract(lookupCellTyped(JSONPATH_PROCESSOR, '"$.refs.add"'));
        const found = findLookupDirective(set)!;
        const resolved = resolveLookup(found, registryWithJsonpathRef());
        return resolved.uri;
      },
      expected: "dynrt://fn-kernel/invoke",
      testTitle: "resolveLookup via jsonpath: '$.refs.add' -> the fn invoke directive",
    },
    {
      run: async () => {
        // resolve via hashmap processor with a number key
        const set = extract(lookupCell("42"));
        const found = findLookupDirective(set)!;
        const resolved = resolveLookup(found, registryWithHashmapKey());
        return resolved.uri;
      },
      expected: "dynrt://fn-kernel/invoke",
      testTitle: "resolveLookup via default hashmap: key 42 -> the registered directive",
    },
    {
      run: async () => {
        const set = extract(lookupCell("43"));
        const found = findLookupDirective(set)!;
        try {
          resolveLookup(found, registryWithHashmapKey());
          return "ok";
        } catch (err) {
          return `err|${err instanceof KeyRouterError ? err.message : String(err)}`;
        }
      },
      expected: "err|no reference matches key '43'",
      testTitle: "resolveLookup with no match -> UnknownReference (key shown via stable string)",
    },
    {
      run: async () => {
        const set = extract(lookupCellTyped("nope", "1"));
        const found = findLookupDirective(set)!;
        try {
          resolveLookup(found, registryWithHashmapKey());
          return "ok";
        } catch (err) {
          return `err|${err instanceof KeyRouterError ? err.message : String(err)}`;
        }
      },
      expected: "err|unknown lookup processor type: 'nope'",
      testTitle: "resolveLookup with unregistered type -> UnknownProcessor",
    },
    {
      run: async () => {
        // inject: parse the lookup cell, inject the resolved directive,
        // re-render, re-extract -> two directives, second is the resolved one
        const code = lookupCellTyped(JSONPATH_PROCESSOR, '"$.refs.add"');
        const set = extract(code);
        const lookup = findLookupDirective(set)!;
        const resolved = resolveLookup(lookup, registryWithJsonpathRef());
        const parser = MicromarkParser.new();
        const root = parseMarkdown(parser, code);
        injectDirective(root, lookup, resolved);
        const rendered = renderMarkdown(parser, root);
        const again = extract(rendered);
        const uris = again.asSlice().map((d) => `${d.format}:${uriToUriString(d.uri)}`);
        return `${again.len()}|${uris.join(" ")}`;
      },
      expected: "2|toml:dynrt://key-router-kernel/lookup toml:dynrt://fn-kernel/invoke",
      testTitle: "injectDirective adds the resolved directive as a new fence; re-extract sees both",
    },
  ];
  const report = new TestReport("key_router_lookup_cases", "key-router-kernel application: lookup parse/resolve/inject (src/domain/lookup.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = await testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
