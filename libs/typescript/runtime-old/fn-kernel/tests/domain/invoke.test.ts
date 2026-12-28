// Data-driven suite for src/domain/invoke.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/domain/invoke.rs: directive discovery,
// op paths, invoke payload parsing, argument resolution (value + invocation),
// to_native.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import { asMap, mapGet, scalarNumber, stableString } from "@dyn-rt/reflect";

import { DefaultFnRegistry } from "../../src/adapters/registry.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { ctxOp, findOurDirective, isInvokePath, opPath, parseInvoke, parseSnippet, resolveInvoke, toNative } from "../../src/domain/invoke.ts";
import type { FnKernelError } from "../../src/error.ts";
import { cell, debugOptNum, debugOptStr, errKind, invokeCellAdd, invokeCellNested, registryWithBasics } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("invoke_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const set = extract(invokeCellAdd());
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const path = opPath(d);
        if (path === undefined) throw new Error("no op path");
        return `${path}|${isInvokePath(path)}`;
      },
      expected: "/invoke|true",
      testTitle: "findOurDirective + opPath + isInvokePath on an invoke cell",
    },
    {
      run: () => {
        const set = extract(cell("dynrt://fn-kernel/ctx/set", 'key = "k"\nvalue = 1\n'));
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const path = opPath(d);
        if (path === undefined) throw new Error("no op path");
        return `${path}|${debugOptStr(ctxOp(path))}`;
      },
      expected: '/ctx/set|Some("set")',
      testTitle: "ctx op path recognition (ctxOp)",
    },
    {
      run: () => {
        const set = extract(cell("dynrt://fn-kernel/ctx/bogus", ""));
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const path = opPath(d);
        if (path === undefined) throw new Error("no op path");
        return debugOptStr(ctxOp(path));
      },
      expected: "None",
      testTitle: "unknown ctx op -> None",
    },
    {
      run: () => {
        const set = extract(invokeCellAdd());
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const spec = parseInvoke(d);
        const stable = stableString(spec.arguments);
        return `${spec.fnName}|${stable.includes("arguments") || stable.includes("a")}`;
      },
      expected: "add|true",
      testTitle: "parseInvoke reads fn_name + arguments table",
    },
    {
      run: () => {
        const set = extract(invokeCellAdd());
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const spec = parseInvoke(d);
        const registry = registryWithBasics();
        const ctx = FnContext.new();
        const [name, args] = resolveInvoke(spec, registry, ctx);
        const a = scalarNumber(args["a"]);
        const b = scalarNumber(args["b"]);
        return `${name}|${debugOptNum(a)}|${debugOptNum(b)}`;
      },
      expected: "add|Some(20)|Some(22)",
      testTitle: "resolveInvoke: value args become native numbers",
    },
    {
      run: () => {
        const set = extract(invokeCellNested());
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const spec = parseInvoke(d);
        const registry = registryWithBasics();
        const ctx = FnContext.new();
        const [name, args] = resolveInvoke(spec, registry, ctx);
        const b = scalarNumber(args["b"]);
        return `${name}|${debugOptNum(b)}`;
      },
      expected: "add|Some(42)",
      testTitle: "resolveInvoke: invocation arg calls the nested fn (double(21)=42)",
    },
    {
      run: () => {
        const set = extract(cell("dynrt://fn-kernel/invoke", 'fn_name = "add"\n\n[arguments.a]\ntype = "magic"\nvalue = 1\n'));
        const d = findOurDirective(set);
        if (d === undefined) throw new Error("no our directive");
        const spec = parseInvoke(d);
        try {
          resolveInvoke(spec, DefaultFnRegistry.new(), FnContext.new());
          return "ok";
        } catch (err) {
          const fnErr = err as FnKernelError;
          return `${errKind(fnErr)}|${fnErr.message}`;
        }
      },
      expected: "ArgError|argument error: argument 'a' has unknown type 'magic' (expected value|invocation)",
      testTitle: "unknown arg type -> ArgError",
    },
    {
      run: () => {
        const tree = parseSnippet("toml", "x = 1\n");
        const native = toNative(tree);
        const map = asMap(native);
        if (map === undefined) throw new Error("not a map");
        const x = scalarNumber(mapGet(map, "x"));
        return debugOptNum(x);
      },
      expected: "Some(1)",
      testTitle: "toNative normalizes snippet trees to native types (number not string)",
    },
  ];
  const report = new TestReport("fn_invoke_cases", "fn-kernel domain: directive discovery + invoke parsing/resolution (src/domain/invoke.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
