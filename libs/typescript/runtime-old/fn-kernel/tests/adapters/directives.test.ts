// Data-driven suite for src/adapters/directives.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/fn-kernel/tests/adapters/directives.rs: the typed
// directive builders — InvokePayload/CtxPayload/CtxOp round-trips in
// toml/json/yaml, FnCell compose -> parse -> typedDirectives, fromCell, and
// the toInvokeSpec bridge into the domain's resolve path.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { extract } from "@dyn-rt/md-directive";
import { Directives } from "@dyn-rt/md-directive";
import { scalarNumber } from "@dyn-rt/reflect";
import { uriToUriString } from "@dyn-rt/uri";

import type { ArgumentPayload } from "../../src/adapters/directives.ts";
import { CtxOp, ctxOpFromDirective, ctxOpToDirective, CtxPayload, FnCell, InvokePayload, ctxUri, invokeUri, typedDirectives } from "../../src/adapters/directives.ts";
import { FnContext } from "../../src/domain/ctx.ts";
import { resolveInvoke } from "../../src/domain/invoke.ts";
import type { FnKernelError } from "../../src/error.ts";
import { errKind, invokeCellNested, registryWithBasics } from "../common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

/** The canonical nested invoke payload: add(a=2, b=double(x=21)). */
function nestedPayload(): InvokePayload {
  const inner: Record<string, ArgumentPayload> = {
    x: { type: "value", value: 21 },
  };
  return InvokePayload.new("add").argValue("a", 2).argInvocation("b", "double", inner);
}

/** Runs `fn`, returning the thrown FnKernelError on throw. */
function catchFnErr(fn: () => unknown): FnKernelError {
  try {
    fn();
  } catch (err) {
    return err as FnKernelError;
  }
  throw new Error("expected an error");
}

test("typed_builder_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        // toml round-trip: typed -> directive -> typed
        const payload = nestedPayload();
        const directive = payload.toDirective("toml");
        if (uriToUriString(directive.uri) !== "dynrt://fn-kernel/invoke") throw new Error("uri mismatch");
        if (directive.format !== "toml") throw new Error("format mismatch");
        const back = InvokePayload.fromDirective(directive);
        return `${back.equals(payload)}|${(directive.body ?? "").includes('type = "invocation"')}`;
      },
      expected: "true|true",
      testTitle: "invoke payload toml round-trip (typed -> directive -> typed)",
    },
    {
      run: () => {
        // json + yaml round-trips: same typed payload, different wire format
        const payload = nestedPayload();
        let same = true;
        for (const format of ["json", "yaml"]) {
          const directive = payload.toDirective(format);
          if (directive.format !== format) same = false;
          same = same && InvokePayload.fromDirective(directive).equals(payload);
        }
        return `${same}`;
      },
      expected: "true",
      testTitle: "invoke payload json/yaml round-trips equal the toml one",
    },
    {
      run: () => {
        const payload = InvokePayload.new("add").argValue("a", 2);
        const fence = payload.toFence("toml");
        return `${fence.startsWith("```toml dynrt://fn-kernel/invoke\n")}|${fence.trimEnd().endsWith("```")}`;
      },
      expected: "true|true",
      testTitle: "toFence renders the spaced fence form",
    },
    {
      run: () => {
        // FnCell compose -> markdown -> parse -> typed views
        const cellMd = FnCell.new().ctx(CtxOp.Set, CtxPayload.set("answer", 40), "toml").invoke(InvokePayload.new("read_ctx"), "toml").ctx(CtxOp.Keys, undefined, "toml").toMarkdown();
        const set = Directives.fromCode(cellMd);
        const typed = typedDirectives(set);
        const summary = typed.map(([, t]) => (t.kind === "invoke" ? `invoke:${t.payload.fnName}` : `ctx:${t.op}:${t.payload?.key ?? ""}`));
        return `${typed.length}|${summary.join(";")}`;
      },
      expected: "3|ctx:set:answer;invoke:read_ctx;ctx:keys:",
      testTitle: "FnCell composes ctx/set + invoke + ctx/keys; parse + typedDirectives reads them back",
    },
    {
      run: () => {
        // fromCell reads the first invoke directive out of raw markdown
        const payload = InvokePayload.fromCell(invokeCellNested());
        if (payload === undefined) throw new Error("no invoke payload");
        return `${payload.fnName}|${payload.equals(nestedPayload())}`;
      },
      expected: "add|true",
      testTitle: "InvokePayload.fromCell extracts the typed payload from a cell",
    },
    {
      run: () => {
        // toInvokeSpec bridges into the domain resolve path
        const payload = nestedPayload();
        const spec = payload.toInvokeSpec();
        const registry = registryWithBasics();
        const ctx = FnContext.new();
        const [name, args] = resolveInvoke(spec, registry, ctx);
        const a = scalarNumber(args["a"]);
        const b = scalarNumber(args["b"]);
        if (a === undefined || b === undefined) throw new Error("missing args");
        return `${name}|${a}|${b}`;
      },
      expected: "add|2|42",
      testTitle: "toInvokeSpec + domain resolveInvoke resolves value + invocation args",
    },
    {
      run: () => {
        // ctx deconstruct: typed op + payload from a directive
        const directive = ctxOpToDirective(CtxOp.Set, CtxPayload.set("answer", 40), "toml");
        const [op, payload] = ctxOpFromDirective(directive);
        if (payload === undefined) throw new Error("no payload");
        return `${op === CtxOp.Set}|${payload.key ?? ""}|${String(payload.value)}`;
      },
      expected: "true|answer|40",
      testTitle: "ctxOp toDirective/fromDirective round-trip (set with key+value)",
    },
    {
      run: () => {
        // keys is a pure-URI directive: no body
        const directive = ctxOpToDirective(CtxOp.Keys, undefined, "toml");
        const [op, payload] = ctxOpFromDirective(directive);
        return `${uriToUriString(directive.uri)}|${op === CtxOp.Keys}|${payload === undefined && !directive.hasBody()}`;
      },
      expected: "dynrt://fn-kernel/ctx/keys|true|true",
      testTitle: "ctx/keys is a pure-URI directive (no body)",
    },
    {
      run: () => {
        // error cases: foreign directive, unknown op path
        const foreign = [...extract("```toml dynrt://other-kernel/x\ny = 1\n```\n").asSlice()][0]!;
        const err1 = catchFnErr(() => InvokePayload.fromDirective(foreign));
        const unknown = [...extract("```toml dynrt://fn-kernel/bogus\ny = 1\n```\n").asSlice()][0]!;
        const err2 = catchFnErr(() => ctxOpFromDirective(unknown));
        return `${errKind(err1)}|${errKind(err2)}`;
      },
      expected: "Payload|Payload",
      testTitle: "fromDirective errors (Payload) on foreign uri / unknown op path",
    },
    {
      run: () => {
        // uri helpers
        return `${uriToUriString(invokeUri())}|${uriToUriString(ctxUri(CtxOp.Reset))}`;
      },
      expected: "dynrt://fn-kernel/invoke|dynrt://fn-kernel/ctx/reset",
      testTitle: "invokeUri / ctxUri helpers",
    },
  ];
  const report = new TestReport("fn_typed_directive_cases", "fn-kernel adapters: typed directive builders (src/adapters/directives.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
