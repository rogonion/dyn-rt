// Data-driven suite for src/domain.ts (ADR 0004/0009), mirroring
// libs/rust/runtime/md-directive/tests/domain.rs: parseCodeInfo (the
// info-string grammar: required format token + absolute-URI tag, spaced and
// url-like forms, any scheme), Directive.is / toFence / toFenceUrl, and
// DirectiveQuery.matches.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { uriToUriString } from "@dyn-rt/uri";
import { DirectiveQuery, directive, parseCodeInfo } from "../src/index.ts";
import type { Directive } from "../src/index.ts";

function parseInfo(info: string): string {
  const parsed = parseCodeInfo(info);
  return parsed === undefined ? "" : `${parsed.format}|${uriToUriString(parsed.uri)}`;
}

test("parse_code_info_cases", () => {
  const testData: [string, string][] = [
    // spaced form: format token then the absolute URI
    ["toml dynrt://md-router-kernel/config", "toml|dynrt://md-router-kernel/config"],
    ["toml dynrt://md-router-kernel/config?op=run", "toml|dynrt://md-router-kernel/config?op=run"],
    ["toml dynrt://fn-kernel/invoke/run", "toml|dynrt://fn-kernel/invoke/run"],
    // any scheme tags: https, mailto (opaque)
    ["json https://example.com/api/status", "json|https://example.com/api/status"],
    ["text mailto:ada@example.com", "text|mailto:ada@example.com"],
    // url-like form: the whole URI after the first '?'
    ["toml?dynrt://fn-kernel/invoke", "toml|dynrt://fn-kernel/invoke"],
    ["toml?dynrt://reference-router-kernel/lookup?op=run&db=jsonpath", "toml|dynrt://reference-router-kernel/lookup?op=run&db=jsonpath"],
    ["yaml?https://example.com/x", "yaml|https://example.com/x"],
    // NOT directives: no format token, no absolute URI, plain info strings
    ["dynrt://md-router-kernel/config", ""], // bare URI fence: format REQUIRED
    ["rust", ""],
    ["toml", ""],
    ["", ""],
    ["toml relative/path", ""], // relative ref is not a tag
    ["toml //host/path", ""], // network-path relative ref is not absolute
    ["toml dynrt=old-style", ""], // no scheme colon
  ];
  const report = new TestReport("parse_code_info_cases", "md-directive domain parseCodeInfo: info-string grammar (src/domain.ts)");
  for (const [info, expected] of testData) {
    report.beginCase(newTestTitle(`info ${JSON.stringify(info)}`));
    const got = parseInfo(info);
    if (got !== expected) {
      report.failCase(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("directive_render_and_identity_cases", () => {
  // (info, toFenceUrl render of a directive built from info + body, is() check)
  const testData: [string, string, string][] = [
    ["toml dynrt://md-router-kernel/config?op=run", '```toml?dynrt://md-router-kernel/config?op=run\nname = "x"\n```\n', "dynrt://md-router-kernel/config"],
    ["toml?dynrt://fn-kernel/invoke", '```toml?dynrt://fn-kernel/invoke\nfn_name = "f"\n```\n', "dynrt://fn-kernel/invoke?x=1"], // query is data, not identity
    ["text mailto:ada@example.com", "```text?mailto:ada@example.com\n```\n", "mailto:ada@example.com"], // pure-URI: no body line
  ];
  const report = new TestReport("directive_render_and_identity_cases", "md-directive domain Directive.toFence/toFenceUrl/is (src/domain.ts)");
  for (const [info, expectedFenceUrl, isTarget] of testData) {
    report.beginCase(newTestTitle(`info ${JSON.stringify(info)}`));
    const parsed = parseCodeInfo(info);
    if (parsed === undefined) {
      report.failCase("info does not parse");
      continue;
    }
    const body = info.startsWith("text mailto") ? undefined : info.includes("invoke") ? 'fn_name = "f"' : 'name = "x"';
    const d = directive(parsed.uri, parsed.format, body);
    const got = `${d.toFenceUrl()}|${d.is(isTarget)}`;
    const expected = `${expectedFenceUrl}|true`;
    if (got !== expected) {
      report.failCase(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

test("query_matches_cases", () => {
  // builds a directive from (info, body)
  const mk = (info: string, body: string | undefined): Directive => {
    const parsed = parseCodeInfo(info);
    if (parsed === undefined) {
      throw new Error(`info ${JSON.stringify(info)} does not parse`);
    }
    return directive(parsed.uri, parsed.format, body);
  };
  const dConfig = mk("toml dynrt://md-router-kernel/config?op=run", 'name = "x"');
  const dInvoke = mk("toml dynrt://fn-kernel/invoke", 'fn_name = "f"');
  const dPureLookup = mk("text dynrt://reference-router-kernel/lookup?op=resolve", undefined);
  const dMailto = mk("text mailto:ada@example.com", undefined);

  const testData: [string, DirectiveQuery, boolean][] = [
    ["scheme dynrt", new DirectiveQuery().scheme("dynrt"), true],
    ["scheme https", new DirectiveQuery().scheme("https"), false],
    ["authority exact", new DirectiveQuery().authority("md-router-kernel"), true],
    ["authority_prefix md-router-kernel", new DirectiveQuery().authorityPrefix("md-router-kernel"), true],
    ["authority_prefix partial label md", new DirectiveQuery().authorityPrefix("md"), false],
    ["path config", new DirectiveQuery().path("config"), true],
    ["path invoke", new DirectiveQuery().path("invoke"), false],
    ["format toml", new DirectiveQuery().format("toml"), true],
    ["format text", new DirectiveQuery().format("text"), false],
    ["has_body true", new DirectiveQuery().hasBody(true), true],
    ["has_body false", new DirectiveQuery().hasBody(false), false],
    ["param op=run", new DirectiveQuery().param("op", "run"), true],
    ["param op=exec", new DirectiveQuery().param("op", "exec"), false],
    ["param present op", new DirectiveQuery().param("op"), true],
    ["composed scheme+path+format", new DirectiveQuery().scheme("dynrt").path("config").format("toml"), true],
  ];
  const report = new TestReport("query_matches_cases", "md-directive domain DirectiveQuery.matches over a config directive (src/domain.ts)");
  for (const [title, query, expected] of testData) {
    report.beginCase(newTestTitle(title));
    const got = query.matches(dConfig);
    if (got !== expected) {
      report.failCase(`expected ${expected}, got ${got}`);
    }
  }
  // pure-URI + non-dynrt directives
  const extra: [string, Directive, DirectiveQuery, boolean][] = [
    ["pure lookup has_body(false) matches", dPureLookup, new DirectiveQuery().hasBody(false), true],
    ["pure lookup param op=resolve matches", dPureLookup, new DirectiveQuery().param("op", "resolve"), true],
    ["mailto scheme matches mailto directive", dMailto, new DirectiveQuery().scheme("mailto"), true],
    ["invoke directive is not config path", dInvoke, new DirectiveQuery().path("config"), false],
  ];
  for (const [title, d, query, expected] of extra) {
    report.beginCase(newTestTitle(title));
    const got = query.matches(d);
    if (got !== expected) {
      report.failCase(`expected ${expected}, got ${got}`);
    }
  }
  report.finish();
});
