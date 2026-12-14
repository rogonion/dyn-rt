// Data-driven suites for the markdown module (ADR 0004/0009):
// tests src/application.ts + src/adapters/micromark.ts — conformance over the
// shared libs/testdata/markdown/*.md fixtures (parse -> render -> re-parse
// round-trip stability) plus targeted cases mirroring libs/rust/comrak-markdown
// tests (heading children, html block, list, code block info string,
// renderStream chunks, parseWith hooks).

import { readdirSync } from "node:fs";
import { test } from "vitest";
import { TestReport, newTestTitle, testdataPath, readTestdata } from "@dyn-rt/test-support";
import { MicromarkParser, parse, render, renderStream, parseWith } from "../src/index.ts";
import type { Document, Node, PostProcessor } from "../src/index.ts";

const parser = MicromarkParser.new();

interface MdCase {
  testTitle?: string;
  run: () => unknown;
  expected: unknown;
}

const mdCases: MdCase[] = [
  {
    testTitle: "parse: heading + paragraph children of the document",
    run: () => {
      const doc = parse(parser, "# Title\n\nHello world\n");
      return doc.children.map((c: Node) => c.type).join(",");
    },
    expected: "heading,paragraph",
  },
  {
    testTitle: "render round-trips a parsed document",
    run: () => render(parser, parse(parser, "# Title\n\nHello *world*\n")),
    expected: "# Title\n\nHello *world*\n",
  },
  {
    testTitle: "renderStream yields one chunk per top-level block",
    run: () => renderStream(parser, parse(parser, "# A\n\ntext\n\n- x\n- y\n")).length,
    expected: 3,
  },
  {
    testTitle: "parseWith: hook rewrites text nodes in place",
    run: () => {
      const hook: PostProcessor = {
        processNode(node: Node) {
          if (node.type === "text") (node as { value: string }).value = (node as { value: string }).value.toUpperCase();
        },
      };
      const doc = parseWith(parser, "hello", [hook]);
      return render(parser, doc).trim();
    },
    expected: "HELLO",
  },
  {
    testTitle: "html comment block is a first-class html node",
    run: () => {
      const doc = parse(parser, "<!--dynrt-directive-->\n\ntext\n");
      return doc.children[0]!.type;
    },
    expected: "html",
  },
  {
    testTitle: "code block keeps its info string (the directive tag carrier)",
    run: () => {
      const doc = parse(parser, '```toml dynrt://fn-kernel/invoke\nfn_name = "x"\n```\n');
      const block = doc.children[0] as { type: string; lang?: string; meta?: string };
      return `${block.type}:${block.lang}:${block.meta}`;
    },
    expected: "code:toml:dynrt://fn-kernel/invoke",
  },
  {
    testTitle: "GFM table parses to a table node",
    run: () => {
      const doc = parse(parser, "| a | b |\n|---|---|\n| 1 | 2 |\n");
      return doc.children[0]!.type;
    },
    expected: "table",
  },
  {
    testTitle: "GFM strikethrough parses to delete inline",
    run: () => {
      const doc = parse(parser, "~~gone~~\n");
      const para = doc.children[0] as { children: Node[] };
      return para.children[0]!.type;
    },
    expected: "delete",
  },
  {
    testTitle: "list parses with item count",
    run: () => {
      const doc = parse(parser, "- a\n- b\n- c\n");
      const list = doc.children[0] as { type: string; children: unknown[] };
      return `${list.type}:${list.children.length}`;
    },
    expected: "list:3",
  },
];

test("markdown cases (src/application.ts, src/adapters/micromark.ts)", () => {
  const report = new TestReport("markdown_cases", "parse/render/renderStream/parseWith (src/application.ts, src/adapters/micromark.ts)");
  for (const testCase of mdCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const got = testCase.run();
    if (got !== testCase.expected) {
      report.failCase(`expected ${JSON.stringify(testCase.expected)}, got ${JSON.stringify(got)}`);
    }
  }
  report.finish();
});

// ---------------------------------------------------------------------------
// Shared fixtures (ADR 0004 tier 2): libs/testdata/markdown/*.md, shared with
// the Rust comrak-markdown crate. Node type names are mdast names (blockquote,
// code, html, thematicBreak, footnoteDefinition) where comrak uses its own
// (block_quote, code_block, html_block, thematic_break, footnote_definition).
// GFM alerts and description lists are comrak extensions micromark does not
// have, so showcase-guide.md parses those as blockquote / paragraphs here.
// ---------------------------------------------------------------------------

/** Deep-clone a tree without source `position` fields (render normalizes
 * whitespace, which legitimately shifts offsets). */
function stripPosition(node: unknown): unknown {
  if (Array.isArray(node)) return node.map(stripPosition);
  if (node !== null && typeof node === "object") {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(node as Record<string, unknown>)) {
      if (key === "position") continue;
      out[key] = stripPosition((node as Record<string, unknown>)[key]);
    }
    return out;
  }
  return node;
}

function textOf(node: unknown): string {
  if (node === null || typeof node !== "object") return "";
  const n = node as { value?: unknown; children?: unknown[] };
  if (typeof n.value === "string") return n.value;
  return (n.children ?? []).map(textOf).join(" ");
}

interface ParseFileCase {
  testTitle: string;
  file: string;
  topTypes: string[];
  textSpot: string;
}

const parseFileCases: ParseFileCase[] = [
  { testTitle: "article.md parses to heading/paragraph/code/heading/paragraph", file: "article.md", topTypes: ["heading", "paragraph", "code", "heading", "paragraph"], textSpot: "Guide" },
  { testTitle: "headings.md parses to six headings", file: "headings.md", topTypes: ["heading", "heading", "heading", "heading", "heading", "heading"], textSpot: "H6" },
  { testTitle: "html-directive.md keeps the dynrt comment as an html node", file: "html-directive.md", topTypes: ["html", "paragraph"], textSpot: "dynrt:kernel" },
  { testTitle: "inline-soup.md parses to one rich paragraph", file: "inline-soup.md", topTypes: ["paragraph"], textSpot: "" },
  { testTitle: "loose-list.md parses to a list", file: "loose-list.md", topTypes: ["list"], textSpot: "" },
  { testTitle: "mega.md parses to the full mixed tree", file: "mega.md", topTypes: ["heading", "paragraph", "table", "blockquote", "code", "list", "html", "thematicBreak"], textSpot: "slug" },
  { testTitle: "nested-lists.md parses to a list with nested lists", file: "nested-lists.md", topTypes: ["list"], textSpot: "" },
  { testTitle: "nested-quote.md parses to a nested blockquote", file: "nested-quote.md", topTypes: ["blockquote"], textSpot: "deep" },
  { testTitle: "ordered-nested.md parses to an ordered list with a nested list", file: "ordered-nested.md", topTypes: ["list"], textSpot: "" },
  { testTitle: "setext-code-hr.md parses to heading/code/thematicBreak", file: "setext-code-hr.md", topTypes: ["heading", "code", "thematicBreak"], textSpot: "Setext" },
  {
    testTitle: "showcase-cell.md: a code cell carrying dynrt directives (comment + dynrt.args.json fence)",
    file: "showcase-cell.md",
    topTypes: ["html", "heading", "paragraph", "code", "paragraph", "code", "paragraph"],
    textSpot: "quarterly",
  },
  {
    testTitle: "showcase-guide.md: guide with nested lists, footnote (alerts/description list fall back to quote/paragraphs)",
    file: "showcase-guide.md",
    topTypes: [
      "heading",
      "paragraph",
      "heading",
      "list",
      "heading",
      "list",
      "heading",
      "blockquote",
      "blockquote",
      "paragraph",
      "heading",
      "paragraph",
      "paragraph",
      "paragraph",
      "paragraph",
      "footnoteDefinition",
    ],
    textSpot: "dynrt:kernel",
  },
  {
    testTitle: "showcase-readme.md: realistic README (tasklist, code in bash/toml/json/yaml/rust/js, table, quote, hr)",
    file: "showcase-readme.md",
    topTypes: [
      "heading",
      "paragraph",
      "paragraph",
      "heading",
      "list",
      "heading",
      "code",
      "heading",
      "code",
      "heading",
      "code",
      "heading",
      "code",
      "heading",
      "code",
      "code",
      "heading",
      "table",
      "blockquote",
      "paragraph",
      "thematicBreak",
    ],
    textSpot: "cargo add dyn-rt",
  },
  { testTitle: "table.md parses to a table node", file: "table.md", topTypes: ["table"], textSpot: "" },
];

test("shared testdata markdown parse shapes (libs/testdata/markdown)", () => {
  const report = new TestReport("markdown_testdata_parse_shapes", "parse direction: each libs/testdata/markdown/*.md -> top-level mdast types + text spot (src/adapters/micromark.ts)");
  for (const testCase of parseFileCases) {
    report.beginCase(newTestTitle(testCase.testTitle));
    const doc = parse(parser, readTestdata("markdown", testCase.file));
    const gotTypes = doc.children.map((c: Node) => c.type);
    if (gotTypes.join(",") !== testCase.topTypes.join(",")) {
      report.failCase(`${testCase.file}: expected top types ${testCase.topTypes.join(",")}, got ${gotTypes.join(",")}`);
      continue;
    }
    if (testCase.textSpot !== "" && !textOf(doc).includes(testCase.textSpot)) {
      report.failCase(`${testCase.file}: text missing ${JSON.stringify(testCase.textSpot)}`);
    }
  }
  report.finish();
});

test("shared testdata markdown fixtures round-trip (libs/testdata/markdown)", () => {
  const files = readdirSync(testdataPath("markdown")).filter((f) => f.endsWith(".md"));
  const report = new TestReport("markdown_testdata_roundtrip", `parse->render->re-parse tree stability (modulo position) + render fixed-point over libs/testdata/markdown (${files.length} files)`);
  for (const file of files) {
    report.beginCase(newTestTitle(file));
    const text = readTestdata("markdown", file);
    const tree1 = parse(parser, text);
    const rendered1 = render(parser, tree1);
    const tree2 = parse(parser, rendered1);
    const rendered2 = render(parser, tree2);
    // (a) the render must re-parse to the same tree, ignoring source positions
    if (JSON.stringify(stripPosition(tree1)) !== JSON.stringify(stripPosition(tree2))) {
      report.failCase(`${file}: re-parse of the render differs from the original tree (modulo position)`);
      continue;
    }
    // (b) the rendered form must be a fixed point of parse+render
    if (rendered1 !== rendered2) {
      report.failCase(`${file}: render is not idempotent: ${JSON.stringify(rendered1)} vs ${JSON.stringify(rendered2)}`);
    }
  }
  report.finish();
});
