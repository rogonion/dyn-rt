// Data-driven suite for src/adapters/serde.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/md-directive/tests/adapters/directive_serde.rs: payload
// (de)serialization of directive bodies into typed shapes — `cast<T>()`,
// `directiveFromTyped` / `directivePure`, `toPayload` / `fromPayload`,
// `fenceOf` / `fenceUrlOf`, `extractFirst`, and the `DirectiveCell` builder
// round-trip (build markdown -> parse -> query -> cast back), including
// pure-URI directives.
//
// The typed shape here is a LOCAL test double: each consumer defines its own
// directive shape; md-directive only provides the machinery.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { uriBuilder, uriToUriString } from "@dyn-rt/uri";
import type { Uri } from "@dyn-rt/uri";
import { Directives } from "../../src/index.ts";
import { adapters } from "../../src/index.ts";
import { codeCellOf } from "../common.ts";

const { DirectiveCell, cast, directiveFromTyped, directivePure, extractFirst, fenceOf, fenceUrlOf, fromPayload, toPayload } = adapters;

/** A local directive shape (stands in for e.g. a kernel's request). */
interface TestDef {
  name: string;
  tags: string[];
  retries: number;
}

function sample(): TestDef {
  return { name: "echo", tags: ["demo", "local"], retries: 3 };
}

/** Builds a directive URI via the validating @dyn-rt/uri builder. */
function uri(scheme: string, host: string, path: string[]): Uri {
  return uriBuilder().scheme(scheme).authorityHost(host).pathSegments(path).build();
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

test("payload_roundtrip_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const d = directiveFromTyped(uri("dynrt", "demo", ["config"]), "toml", sample());
        const back = cast<TestDef>(d);
        return `${back.name}|${back.tags.join(",")}|${back.retries}`;
      },
      expected: "echo|demo,local|3",
      testTitle: "toml: fromTyped -> cast round-trips the typed shape",
    },
    {
      run: () => {
        const raw = toPayload(sample(), "toml");
        const back = fromPayload<TestDef>("toml", raw);
        return `${raw}|${back.name}|${back.retries}`;
      },
      expected: 'name = "echo"\ntags = ["demo", "local"]\nretries = 3\n|echo|3',
      testTitle: "toPayload/fromPayload toml: exact body text and round-trip",
    },
    {
      run: () => {
        const d = directivePure(uri("dynrt", "demo", ["ping"]), "text");
        try {
          cast<TestDef>(d);
          return "no error";
        } catch (err) {
          return errorMessage(err);
        }
      },
      expected: "pure-URI directive dynrt://demo/ping has no body to read",
      testTitle: "cast on a pure-URI directive is a NoBody error, not a throw of a wrong kind",
    },
    {
      run: () => {
        try {
          toPayload(sample(), "nuon");
          return "no error";
        } catch (err) {
          return errorMessage(err);
        }
      },
      expected: "payload serialize error (nuon): unknown format (expected toml|json|yaml)",
      testTitle: "unknown format in toPayload is a PayloadSerialize error",
    },
    {
      run: () => {
        try {
          fromPayload<TestDef>("toml", "= bad");
          return "no error";
        } catch (err) {
          return errorMessage(err).split("\n")[0] ?? "?";
        }
      },
      // TS adaptation: the underlying parser is smol-toml via reflect's deser
      // helper, whose message differs from the Rust toml crate's — the
      // PayloadParse prefix is what the Rust table pins.
      expected: "payload parse error (toml): deserialization failed: toml: Error: Invalid TOML document: unexpected end of key",
      testTitle: "invalid toml body is a PayloadParse error",
    },
    {
      run: () => {
        const d = directiveFromTyped(uri("dynrt", "demo", ["config"]), "json", sample());
        const back = cast<TestDef>(d);
        return `${back.name}|${back.tags.join(",")}|${back.retries}`;
      },
      expected: "echo|demo,local|3",
      testTitle: "json: fromTyped -> cast round-trips",
    },
    {
      run: () => {
        const d = directiveFromTyped(uri("dynrt", "demo", ["config"]), "yaml", sample());
        const back = cast<TestDef>(d);
        return `${back.name}|${back.tags.join(",")}|${back.retries}`;
      },
      expected: "echo|demo,local|3",
      testTitle: "yaml: fromTyped -> cast round-trips",
    },
  ];
  const report = new TestReport("payload_roundtrip_cases", "md-directive adapters serde: body (de)serialization round-trips (src/adapters/serde.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("fence_and_cell_cases", () => {
  const testData: Case[] = [
    {
      run: () => fenceOf(uri("dynrt", "demo", ["config"]), sample(), "toml"),
      expected: '```toml dynrt://demo/config\nname = "echo"\ntags = ["demo", "local"]\nretries = 3\n```\n',
      testTitle: "fenceOf renders the spaced form ```toml dynrt://…",
    },
    {
      run: () => fenceUrlOf(uri("dynrt", "demo", ["invoke", "run"]), sample(), "toml"),
      expected: '```toml?dynrt://demo/invoke/run\nname = "echo"\ntags = ["demo", "local"]\nretries = 3\n```\n',
      testTitle: "fenceUrlOf renders the url-like form ```toml?dynrt://…",
    },
    {
      run: () => {
        // DirectiveCell round-trip: bodied + pure-URI directives in one cell
        const mailtoUri = uriBuilder().scheme("mailto").pathSegments(["ada@example.com"]).build();
        const cell = DirectiveCell.new()
          .add(uri("dynrt", "md-router-kernel", ["config"]), "toml", sample())
          .addRaw(uri("dynrt", "fn-kernel", ["invoke"]), "toml", 'fn_name = "compute"\n')
          .addPure(mailtoUri, "text");
        const markdown = cell.toMarkdown();
        const set = Directives.fromCode(markdown);
        const cfgDirective = set.get("dynrt://md-router-kernel/config");
        if (cfgDirective === undefined) {
          return "no config directive";
        }
        const cfg = cast<TestDef>(cfgDirective);
        const pure = set.get("mailto:ada@example.com");
        const invoke = set.get("dynrt://fn-kernel/invoke");
        return `${set.len()}|${cfg.name}|${(invoke?.body ?? "<none>").replace(/\n/g, "\\n")}|${pure?.hasBody()}`;
      },
      expected: '3|echo|fn_name = "compute"|false',
      testTitle: "DirectiveCell (add + addRaw + addPure) -> toMarkdown -> fromCode -> get/cast round-trips",
    },
    {
      run: () => {
        const empty = DirectiveCell.new();
        return `${empty.len()}|${empty.isEmpty()}`;
      },
      expected: "0|true",
      testTitle: "empty DirectiveCell",
    },
    {
      run: () => {
        const [_id, source] = codeCellOf("mixed.ipynb");
        const set = Directives.fromCode(source);
        // extractFirst casts the first target's body; pure-URI -> NoBody
        const cfg = extractFirst<TestDef>(set, "dynrt://md-router-kernel/config?op=run");
        let pureErr = "no error";
        try {
          extractFirst<TestDef>(set, "mailto:ada@example.com");
        } catch (err) {
          pureErr = errorMessage(err);
        }
        return `${cfg?.name ?? ""}|${pureErr}`;
      },
      expected: "fn|pure-URI directive mailto:ada@example.com has no body to read",
      testTitle: "fixture mixed.ipynb: extractFirst casts a bodied directive; pure-URI target is a NoBody error",
    },
    {
      run: () => {
        // re-render the fixture's directives and re-parse: stable
        const [_id, source] = codeCellOf("mixed.ipynb");
        const set = Directives.fromCode(source);
        const rebuilt = DirectiveCell.fromDirectives([...set.asSlice()]).toMarkdown();
        const reparsed = Directives.fromCode(rebuilt);
        return `${set.len()}|${[...reparsed.iter()].map((d) => uriToUriString(d.uri)).join(";")}`;
      },
      expected:
        "6|dynrt://md-router-kernel/config?op=run;dynrt://fn-kernel/invoke;dynrt://reference-router-kernel/lookup;dynrt://reference-router-kernel/lookup?reference_db_type=jsonpath&op=resolve;mailto:ada@example.com;https://example.com/api/status",
      testTitle: "fixture mixed.ipynb: extract -> re-render fences -> re-parse is stable",
    },
  ];
  const report = new TestReport("fence_and_cell_cases", "md-directive adapters serde: fences, DirectiveCell, extractFirst, fixture round-trip (src/adapters/serde.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
