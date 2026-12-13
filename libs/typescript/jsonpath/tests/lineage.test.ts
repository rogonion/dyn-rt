// Data-driven suite for the LineageIndex port + trie adapter (ADR 0004/0009):
// tests src/domain/lineage.ts and src/adapters/lineage_trie.ts — mirrors
// tests/domain/lineage.rs and tests/adapters/lineage_trie.rs of
// libs/rust/jsonpath.

import { test } from "vitest";
import { TestReport, newTestTitle } from "@dyn-rt/test-support";
import { Direction, FindConfig, JsonPathRegistry, PathPattern, RegexPathTokenizer, SetMode, parsePath, scorePattern } from "../src/index.ts";

const tokenizer = new RegexPathTokenizer();
const pattern = (path: string): PathPattern => PathPattern.new(parsePath(tokenizer, path));

/** A registry pre-loaded like the Rust lineage_trie suite's fixture. */
function fixture(): JsonPathRegistry<void> {
  const registry = new JsonPathRegistry<void>();
  const add = (name: string, path: string) => registry.set(name, pattern(path), undefined, SetMode.FailIfExists);
  add("root", "$");
  add("store", "$.store");
  add("book", "$.store.book");
  add("book0", "$.store.book[0]");
  add("price", "$.store.book[0].price");
  add("title", "$.store.book[0].title");
  add("author", "$..author");
  add("anyBook", "$..book");
  add("bookPrice", "$..book..price");
  add("all", "$[*]");
  return registry;
}

interface LineageCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const lineageCases: LineageCase[] = [
  {
    testTitle: "lineage queries answer nearest-first, not insertion order",
    run: () => {
      const registry = fixture();
      const lineage = registry.lineage();
      const query = pattern("$.store.book[0].price");
      return [
        lineage.ancestors(query).join(","),
        lineage.parent(query),
        lineage.children(pattern("$.store")).join(","),
        lineage.relatives(pattern("$.store.book[0].title")).join(","),
        lineage.selfEntry(pattern("$.store.book[0].price")),
      ].join(" | ");
    },
    expected: "book0,anyBook,book,store,root | book0 | book | price | price",
  },
  {
    testTitle: "find honors direction/includeSelf/maxDepth, still nearest first",
    run: () => {
      const registry = fixture();
      const lineage = registry.lineage();
      const query = pattern("$.store.book[0].price");
      const up = lineage.find(query, FindConfig.new(Direction.Up));
      const down = lineage.find(query, FindConfig.new(Direction.Down).withIncludeSelf(false));
      const capped = lineage.find(query, FindConfig.new(Direction.Up).withMaxDepth(1));
      return [up.join(","), down.join(","), capped.join(",")].join(" | ");
    },
    expected: "bookPrice,price,book0,anyBook,book,store,root |  | bookPrice,price,book0",
  },
  {
    testTitle: "descent index: $..book and $..book..price join the lineage of $.store.book[0].price",
    run: () => {
      const registry = fixture();
      const lineage = registry.lineage();
      const query = pattern("$.store.book[0].price");
      return lineage.ancestors(query).join(",");
    },
    expected: "book0,anyBook,book,store,root",
  },
  {
    testTitle: "matching scores best-first: exact < wildcard < descent < root-level",
    run: () => {
      const registry = fixture();
      const hits = registry.lineage().matching(parsePath(tokenizer, "$.store.book[0].price"));
      return hits.map((hit) => `${hit.name}@${hit.score.tier}`).join(",");
    },
    expected: "price@0,book0@0,book@0,store@0,bookPrice@2,anyBook@2,root@3,all@3",
  },
  {
    testTitle: "tree()/linear() snapshot the trie in DFS order; remove prunes it",
    run: () => {
      const registry = fixture();
      const lineage = registry.lineage();
      const before = lineage.linear().join(",");
      registry.remove("book0");
      const after = lineage.linear().join(",");
      const tree = lineage.tree();
      return `${before} || ${after} || ${tree.children.length > 0}`;
    },
    expected: "root,author,anyBook,bookPrice,all,store,book,book0,price,title || root,author,anyBook,bookPrice,all,store,book,price,title || true",
  },
  {
    testTitle: "scorePattern: exact prefix is tier 0, wildcard tier 1, descent tier 2, root-only tier 3",
    run: () => {
      const path = parsePath(tokenizer, "$.store.book[0].price");
      return [
        scorePattern(pattern("$.store"), path)?.tier,
        scorePattern(pattern("$.store.book[*]"), path)?.tier,
        scorePattern(pattern("$..price"), path)?.tier,
        scorePattern(pattern("$"), path)?.tier,
        scorePattern(pattern("$.other"), path) === undefined,
      ].join(",");
    },
    expected: "0,1,2,3,true",
  },
];

test("lineage cases (src/domain/lineage.ts + adapters/lineage_trie.ts)", () => {
  const report = new TestReport("lineage_cases", "LineageIndex port + TrieLineageIndex adapter (src/domain/lineage.ts, src/adapters/lineage_trie.ts)");
  for (const testCase of lineageCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});
