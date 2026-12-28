// Data-driven suite for src/application.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/md-directive/tests/application.rs: extraction
// (DirectiveCollector -> Directives) over inline markdown and the shared
// libs/testdata/md-directive/*.ipynb fixtures, and the iterator-first query
// surface (iter/search/by_*/get + iterator helpers).

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { asMap, mapGet, scalarNumber, scalarString } from "@dyn-rt/reflect";
import { uriToUriString } from "@dyn-rt/uri";
import { DirectiveQuery, Directives, extract } from "../src/index.ts";
import type { Directive } from "../src/index.ts";
import { codeCellOf, renderDirective } from "./common.ts";

interface Case {
  testTitle?: string;
  run: () => string;
  expected: string;
}

/** Renders a Directives set as `format|uri|body` lines joined by `;`. */
function renderSet(code: string): string {
  return [...extract(code).asSlice()].map(renderDirective).join(";");
}

test("extract_cases", () => {
  const testData: Case[] = [
    {
      run: () => renderSet('```toml dynrt://md-router-kernel/config?op=run\nname = "fn"\n```\n\n```toml dynrt://fn-kernel/invoke\nfn_name = "compute"\n```\n'),
      expected: 'toml|dynrt://md-router-kernel/config?op=run|name = "fn";toml|dynrt://fn-kernel/invoke|fn_name = "compute"',
      testTitle: "spaced tags, document order, bodies kept",
    },
    {
      run: () => renderSet('```toml?dynrt://reference-router-kernel/lookup\nreference_db_type = "jsonpath"\n```\n'),
      expected: 'toml|dynrt://reference-router-kernel/lookup|reference_db_type = "jsonpath"',
      testTitle: "url-like form ```toml?dynrt://… tags the block",
    },
    {
      run: () => renderSet("```text dynrt://reference-router-kernel/lookup?op=resolve\n```\n"),
      expected: "text|dynrt://reference-router-kernel/lookup?op=resolve|<none>",
      testTitle: "empty literal = pure-URI directive (body undefined)",
    },
    {
      run: () => renderSet("```text mailto:ada@example.com\n```\n\n```json https://example.com/api/status\n```\n"),
      expected: "text|mailto:ada@example.com|<none>;json|https://example.com/api/status|<none>",
      testTitle: "non-dynrt schemes (mailto opaque, https) are directives too — scheme-agnostic",
    },
    {
      run: () => renderSet("```toml\nplain = true\n```\n"),
      expected: "",
      testTitle: "plain fence (no URI tag) is not a directive",
    },
    {
      run: () => renderSet("```dynrt://no-format/x\nbody\n```\n"),
      expected: "",
      testTitle: "bare URI fence WITHOUT a format token is not a directive",
    },
    {
      run: () => renderSet("# just markdown\n\nno fences\n"),
      expected: "",
      testTitle: "plain markdown extracts nothing",
    },
    {
      run: () => renderSet(codeCellOf("mixed.ipynb")[1]),
      expected:
        'toml|dynrt://md-router-kernel/config?op=run|name = "fn"\\ntags = ["fn", "local"];toml|dynrt://fn-kernel/invoke|fn_name = "compute";toml|dynrt://reference-router-kernel/lookup|reference_db_type = "jsonpath";text|dynrt://reference-router-kernel/lookup?reference_db_type=jsonpath&op=resolve|<none>;text|mailto:ada@example.com|<none>;json|https://example.com/api/status|<none>',
      testTitle: "fixture mixed.ipynb: 6 directives (bodies + pure-URI, url-like, non-dynrt); plain and no-format fences skipped",
    },
    {
      run: () => renderSet(codeCellOf("no-directives.ipynb")[1]),
      expected: "",
      testTitle: "fixture no-directives.ipynb: nothing",
    },
  ];
  const report = new TestReport("extract_cases", "md-directive application extract over micromark markdown (src/application.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

const MIXED =
  '```toml dynrt://md-router-kernel/config?op=run\nname = "echo"\n```\n\n```toml dynrt://fn-kernel/invoke\nfn_name = "compute"\n```\n\n```toml?dynrt://reference-router-kernel/lookup\nreference_db_type = "jsonpath"\n```\n\n```text dynrt://reference-router-kernel/lookup?op=resolve\n```\n\n```text mailto:ada@example.com\n```\n';

function mixed(): Directives {
  return Directives.fromCode(MIXED);
}

/** Renders an iterator of directives as `format|uri` joined by `;`. */
function tags(iter: Iterable<Directive>): string {
  return [...iter].map((d) => `${d.format}|${uriToUriString(d.uri)}`).join(";");
}

test("iterator_first_query_cases", () => {
  const testData: Case[] = [
    {
      run: () => {
        const set = mixed();
        return `${set.len()}|${set.isEmpty()}`;
      },
      expected: "5|false",
      testTitle: "len/is_empty over the mixed cell",
    },
    {
      run: () => tags(mixed().iter()),
      expected:
        "toml|dynrt://md-router-kernel/config?op=run;toml|dynrt://fn-kernel/invoke;toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
      testTitle: "iter() yields ALL directives in document order",
    },
    {
      run: () => {
        const d = mixed().get("dynrt://reference-router-kernel/lookup");
        return d === undefined ? "" : renderDirective(d);
      },
      expected: 'toml|dynrt://reference-router-kernel/lookup|reference_db_type = "jsonpath"',
      testTitle: "get(uri): first target match (query/body are data — the bodied lookup wins over the pure one)",
    },
    {
      run: () => {
        const d = mixed().get("mailto:ada@example.com");
        return d === undefined ? "" : renderDirective(d);
      },
      expected: "text|mailto:ada@example.com|<none>",
      testTitle: "get works for opaque (non-hierarchical) URIs",
    },
    {
      run: () => tags(mixed().byScheme("dynrt")),
      expected: "toml|dynrt://md-router-kernel/config?op=run;toml|dynrt://fn-kernel/invoke;toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve",
      testTitle: "by_scheme filters by URI scheme",
    },
    {
      run: () => tags(mixed().byAuthorityPrefix("reference-router-kernel")),
      expected: "toml|dynrt://reference-router-kernel/lookup;text|dynrt://reference-router-kernel/lookup?op=resolve",
      testTitle: "by_authority_prefix matches the lookup address (both flavors)",
    },
    {
      run: () => tags(mixed().byPath("invoke")),
      expected: "toml|dynrt://fn-kernel/invoke",
      testTitle: "by_path matches single-segment path",
    },
    {
      run: () => tags(mixed().byQuery("op", "resolve")),
      expected: "text|dynrt://reference-router-kernel/lookup?op=resolve",
      testTitle: "by_query reads URI query params (percent-decoded)",
    },
    {
      run: () => tags(mixed().byFormat("text")),
      expected: "text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
      testTitle: "by_format selects by code-block type",
    },
    {
      run: () => tags(mixed().withBody(false)),
      expected: "text|dynrt://reference-router-kernel/lookup?op=resolve;text|mailto:ada@example.com",
      testTitle: "with_body(false) = pure-URI directives only",
    },
    {
      run: () => tags(mixed().search(new DirectiveQuery().scheme("dynrt").authorityPrefix("reference-router-kernel").hasBody(true))),
      expected: "toml|dynrt://reference-router-kernel/lookup",
      testTitle: "combined search: scheme + authority_prefix + has_body",
    },
    {
      run: () => {
        const set = mixed();
        // Iterator helpers directly on a query result: filter/map/find/reduce/next
        const tomlCount = set
          .byScheme("dynrt")
          .filter((d) => d.format === "toml")
          .reduce((acc) => acc + 1, 0);
        const uris = [...set.iter().map((d) => uriToUriString(d.uri))].join(",");
        const found = set.iter().find((d) => d.uri.scheme === "mailto");
        const foundStr = found === undefined ? "" : uriToUriString(found.uri);
        const bodies = set
          .iter()
          .map((d) => d.body?.length ?? 0)
          .reduce((a, b) => a + b, 0);
        const it = set.withBody(false);
        const firstPure = it.next().value;
        const firstPureStr = firstPure === undefined ? "" : uriToUriString(firstPure.uri);
        return `${tomlCount}|${uris}|${foundStr}|${bodies}|${firstPureStr}`;
      },
      expected:
        "3|dynrt://md-router-kernel/config?op=run,dynrt://fn-kernel/invoke,dynrt://reference-router-kernel/lookup,dynrt://reference-router-kernel/lookup?op=resolve,mailto:ada@example.com|mailto:ada@example.com|62|dynrt://reference-router-kernel/lookup?op=resolve",
      testTitle: "iterator helpers on query results: filter/reduce/map/find/next",
    },
  ];
  const report = new TestReport("iterator_first_query_cases", "md-directive application Directives: iter/search/by_*/get + iterator helpers (src/application.ts)");
  for (const testCase of testData) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("body_reflect_cases", () => {
  const testData: [string, string][] = [
    ['```toml dynrt://a/b\nname = "echo"\nretries = 3\n```\n', "echo|3|true"],
    ["```text dynrt://a/b?op=run\n```\n", "<none>|-|false"],
  ];
  const report = new TestReport(
    "body_reflect_cases",
    "md-directive application Directive.bodyReflect: body parsed as its declared format via reflect deser helpers; undefined for pure-URI (src/application.ts)",
  );
  for (const [code, expected] of testData) {
    report.beginCase(newTestTitle(`code ${JSON.stringify(code)}`));
    const set = extract(code);
    const d = set.asSlice()[0];
    if (d === undefined) {
      report.failCase("no directive extracted");
      continue;
    }
    const tree = d.bodyReflect();
    let got: string;
    if (tree === undefined) {
      got = `<none>|-|${d.hasBody()}`;
    } else {
      const map = asMap(tree);
      const name = map === undefined ? "<none>" : (scalarString(mapGet(map, "name")) ?? "<none>");
      const retries = map === undefined ? "-" : (scalarNumber(mapGet(map, "retries"))?.toString() ?? "-");
      got = `${name}|${retries}|${d.hasBody()}`;
    }
    if (got !== expected) {
      report.failCase(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
