// Data-driven suite for the jsonpath parse use cases (ADR 0004/0009):
// tests src/application/parse.rs + src/adapters/regex_tokenizer.ts —
// mirrors tests/application/parse.rs of libs/rust/jsonpath: each case parses
// the source path and the rendered AST must round-trip to the expected
// canonical form.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { RegexPathTokenizer, parsePath, renderSegments, descentSegment, descentSegments, indexSegment, keySegment, rootSegment, wildcardSegment } from "../src/index.ts";

interface ParseCase {
  testTitle?: string;
  source: string;
  expected: string;
}

const parseCases: ParseCase[] = [
  { testTitle: "standard dot and index path", source: "$.store.book[0].title", expected: "$.store.book[0].title" },
  { testTitle: "basic path with recursive descent", source: "$.store..book[0].title", expected: "$.store..book[0].title" },
  { testTitle: "multiple recursive descents ending in wildcard", source: "$..store..book..*", expected: "$..store..book..*" },
  { testTitle: "string literals containing .. inside brackets", source: "$['a..b']..['c..d']", expected: "$['a..b']..['c..d']" },
  {
    testTitle: "complex symbols with .. inside bracket quotes",
    source: "$['report-data']..['total.sum..()&^']..store.bicycle['item-code']",
    expected: "$['report-data']..['total.sum..()&^']..store.bicycle['item-code']",
  },
  {
    testTitle: "multiple recursive descents with hyphenated keys",
    source: "$['report-data']..['total.sum']..store.bicycle['item-code']",
    expected: "$['report-data']..['total.sum']..store.bicycle['item-code']",
  },
  { testTitle: "slice selector", source: "$.transactions[1:5:2].amount", expected: "$.transactions[1:5:2].amount" },
  { testTitle: "slice selector with negative end", source: "$.transactions[1:-5].amount", expected: "$.transactions[1:-5].amount" },
  { testTitle: "union selector with mixed member types", source: "$.data.user.preferences['theme-settings',\"font-size\",-3]", expected: "$.data.user.preferences['theme-settings','font-size',-3]" },
  { testTitle: "union of indices", source: "$[1,3,5]", expected: "$[1,3,5]" },
  { testTitle: "recursive descent into bracketed numeric-leading key", source: "$..['1st_category'].name", expected: "$..['1st_category'].name" },
  {
    testTitle: "dots inside property key plus chained array indices",
    source: "$.products['item-details..'].dimensions[0].width.dimensions[-2][3].width",
    expected: "$.products['item-details..'].dimensions[0].width.dimensions[-2][3].width",
  },
  { testTitle: "spaces and dots in quoted keys", source: "$['user info']['address.wind'][1].street", expected: "$['user info']['address.wind'][1].street" },
  { testTitle: "wildcard member", source: "$.data[*].price", expected: "$.data.*.price" },
  { testTitle: "bracketed property key", source: "$.store.bicycle['item-code']", expected: "$.store.bicycle['item-code']" },
  { testTitle: "single recursive descent", source: "$..author", expected: "$..author" },
  { testTitle: "escaped single quote inside key containing ..", source: "$['store\\\\'s..item']..id", expected: "$['store\\\\'s..item']..id" },
  { testTitle: "escaped double quote inside key containing ..", source: String.raw`$[\\\"user\\\\\\"name..data\\"]..title`, expected: String.raw`$['\\\"user\\\\\\"name..data\\"']..title` },
  { testTitle: "empty bracketed string key", source: "$['']..author", expected: "$['']..author" },
  { testTitle: "double quotes inside single-quoted key with ..", source: String.raw`$['title_\\"main\\"..part']..id`, expected: String.raw`$['title_\\"main\\"..part']..id` },
  { testTitle: "two recursive descent groups with hyphenated keys (go/js variant)", source: "$['report-data']..['total.sum']", expected: "$['report-data']..['total.sum']" },
  { testTitle: "slice followed by wildcard (js variant)", source: "$.transactions[1:5:2].*", expected: "$.transactions[1:5:2].*" },
  { testTitle: "union of two named keys (go/js variant)", source: "$.data.user.preferences['theme-settings','font-size']", expected: "$.data.user.preferences['theme-settings','font-size']" },
  { testTitle: "union members after a comma+space are still unquoted", source: "$.User['ID', 'Name']", expected: "$.User[ID,Name]" },
  { testTitle: "wildcard member after a comma+space in a union", source: "$['a', *]", expected: "$[a,*]" },
  { testTitle: "hyphenated key without inner dots (go/js variant)", source: "$.products['item-details'].dimensions[0].width", expected: "$.products['item-details'].dimensions[0].width" },
];

test("parse round-trip cases (src/application/parse.ts)", () => {
  const report = new TestReport("parse_cases", "parse_path + render round-trips (src/application/parse.ts, src/adapters/regex_tokenizer.ts)");
  const tokenizer = new RegexPathTokenizer();
  for (const testCase of parseCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = renderSegments(parsePath(tokenizer, testCase.source));
    if (got !== testCase.expected) {
      report.failCase(`parse ${testCase.source}: expected ${testCase.expected}, got ${got}`);
    }
  }
  report.finish();
});

interface AstCase {
  testTitle?: string;
  source: string;
  expectedAst: unknown;
}

const astCases: AstCase[] = [
  {
    testTitle: "$.store.book[0].title parses into the expected AST",
    source: "$.store.book[0].title",
    expectedAst: descentSegments(descentSegment(rootSegment(), keySegment("store"), keySegment("book"), indexSegment(0), keySegment("title"))),
  },
  {
    testTitle: "$.store..book[0].title splits into two descent groups",
    source: "$.store..book[0].title",
    expectedAst: descentSegments(descentSegment(rootSegment(), keySegment("store")), descentSegment(keySegment("book"), indexSegment(0), keySegment("title"))),
  },
  {
    testTitle: "$.data[*].price wildcard member",
    source: "$.data[*].price",
    expectedAst: descentSegments(descentSegment(rootSegment(), keySegment("data"), wildcardSegment(), keySegment("price"))),
  },
];

test("parse AST shape cases (src/application/parse.ts)", () => {
  const report = new TestReport("parse_ast_cases", "parse_path AST structure (src/application/parse.ts)");
  const tokenizer = new RegexPathTokenizer();
  for (const testCase of astCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = parsePath(tokenizer, testCase.source);
    if (JSON.stringify(got) !== JSON.stringify(testCase.expectedAst)) {
      report.failCase(`expected ${JSON.stringify(testCase.expectedAst)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
