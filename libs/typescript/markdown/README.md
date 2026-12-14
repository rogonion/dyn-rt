# @dyn-rt/markdown

Markdown as a mutable tree AST — a general-purpose utility over micromark
(CommonMark + all GFM extensions by default): parse text into a tree, render
it back, stream the render per top-level block, and run post-processor hooks
that can read and rewrite the tree in place. Port of `libs/rust/comrak-markdown`
(built on comrak); this TS port is built on micromark — both are
CommonMark-spec parsers producing a mutable tree, and the TS domain tree is
mdast (plain objects, no arena needed). The module knows nothing about dyn-rt
directives or notebooks; interpretation belongs to consumers.

Features:

- `src/domain.ts` — the tree types (mdast re-exports: `Document` = `Root`, `Node`), the `MarkdownParser` port (parse / render / renderStream), the `PostProcessor` port (the hook loop), and `src/error.ts` — `MarkdownError` (`Parse` | `Render` | `Adapter`)
- `src/application.ts` — `parse`, `render`, `renderStream`, `parseWith` (parse + depth-first post-processor hook loop over the tree)
- `src/adapters/micromark.ts` — `MicromarkParser`: `mdast-util-from-markdown` over micromark with all GFM extensions (tables, strikethrough, task lists, autolinks, footnotes) enabled by default; raw HTML is kept as `html` nodes (directives live in it); render via `mdast-util-to-markdown`

Use cases:

- the substrate for dyn-rt's markdown-directive machinery (md-directive collects directives from the tree) and for the md-uri-router-kernel's stamp insertion / re-render
- any markdown -> AST -> markdown round-trip over the shared fixtures in `libs/testdata/markdown/`

## Contents

- [@dyn-rt/markdown](#dyn-rt-markdown)
  - [Contents](#contents)
  - [`src/domain.ts`](#srcdomaints)
  - [`src/error.ts`](#srcerrorts)
  - [`src/application.ts`](#srcapplicationts)
  - [`src/adapters/micromark.ts`](#srcadaptersmicromarkts)
  - [`src/index.ts`](#srcindexts)

## `src/domain.ts`

The tree types and the two ports.

### `Document`, `Node`, `Mdast`

What they represent: the mdast tree. `Document` is the mdast `Root` node; `Node` is any mdast node (block or inline content). `Mdast` is the namespace re-export of the full `mdast` type package. Purpose: the mutable tree that parsers produce and hooks rewrite — plain data, so ASTs JSON-compare structurally in tests (modulo `position`).

#### example(s)

```ts
import { MicromarkParser, parse } from "@dyn-rt/markdown";

const doc = parse(MicromarkParser.new(), "# Hi\n\ntext\n");
doc.type; // "root"
doc.children.map((c) => c.type); // ["heading", "paragraph"]
```

### `MarkdownParser` (port)

What it is: `parse(text) -> Document`, `render(root) -> string`, `renderStream(root) -> string[]` (one chunk per top-level block). Purpose: swap the markdown engine without touching use cases.

#### example(s)

```ts
import { MicromarkParser, parse, render, renderStream } from "@dyn-rt/markdown";

const parser = MicromarkParser.new();
const doc = parse(parser, "# A\n\ntext\n\n- x\n- y\n");
render(parser, doc); // "# A\n\ntext\n\n- x\n- y\n"
renderStream(parser, doc); // ["# A\n", "text\n", "- x\n- y\n"]
```

### `PostProcessor` (port)

What it is: `processNode(node)` — a hook the `parseWith` loop runs on every node, depth-first. Purpose: read AND rewrite the tree in place (the md-directive collector is exactly this).

#### example(s)

```ts
import { MicromarkParser, parseWith, render } from "@dyn-rt/markdown";

const upper = {
  processNode(node: any) {
    if (node.type === "text") node.value = node.value.toUpperCase();
  },
};
render(MicromarkParser.new(), parseWith(MicromarkParser.new(), "hello", [upper])).trim(); // "HELLO"
```

## `src/error.ts`

`MarkdownError` — the module's closed error vocabulary, thrown (TS `Result` analogue) with a `kind`: `Parse`, `Render`, `Adapter`.

## `src/application.ts`

The use cases over the ports: `parse(parser, text)`, `render(parser, root)`, `renderStream(parser, root)`, and `parseWith(parser, text, hooks)` — parse, then walk the tree depth-first running every hook on each node (the child list is snapshotted per node so hooks may mutate it while walking). Returns the processed document.

#### example(s)

````ts
import { MicromarkParser, parseWith, render } from "@dyn-rt/markdown";
import type { PostProcessor } from "@dyn-rt/markdown";

const collect = {
  fences: [] as string[],
  processNode(n: any) {
    if (n.type === "code") this.fences.push(n.lang ?? "");
  },
};
const parser = MicromarkParser.new();
const doc = parseWith(parser, "```rust\nfn main() {}\n```\n", [collect as PostProcessor]);
collect.fences; // ["rust"]
render(parser, doc); // "```rust\nfn main() {}\n```\n"
````

## `src/adapters/micromark.ts`

`MicromarkParser` — the `MarkdownParser` implementation. `MicromarkParser.new()` enables ALL GFM extensions (default; the full showcase — dyn-rt cell markdown wants it all); `MicromarkParser.commonmark()` is strict CommonMark. Parse: `mdast-util-from-markdown` with `micromark-extension-gfm` + `micromark-extension-gfm-footnote` syntax and the matching mdast extensions. Render: `mdast-util-to-markdown` with `gfmToMarkdown()` + `gfmFootnoteToMarkdown()`. Raw HTML (including `<!-- ... -->` directive comments) is kept as `html` nodes; fenced code keeps its info string split into `lang` + `meta` — the directive tag carrier.

#### example(s)

````ts
import { MicromarkParser, parse, render } from "@dyn-rt/markdown";

const parser = MicromarkParser.new();

// GFM table
const table = parse(parser, "| a | b |\n|---|---|\n| 1 | 2 |\n");
table.children[0]?.type; // "table"

// GFM strikethrough
const del = parse(parser, "~~gone~~\n");
(del.children[0] as any).children[0].type; // "delete"

// directive carrier: info string splits into lang + meta
const doc = parse(parser, '```toml dynrt://fn-kernel/invoke\nfn_name = "x"\n```\n');
const fence = doc.children[0] as any;
`${fence.type}:${fence.lang}:${fence.meta}`; // "code:toml:dynrt://fn-kernel/invoke"

// html comment directive stays an html node
const html = parse(parser, "<!--dynrt-directive-->\n\ntext\n");
html.children[0]?.type; // "html"

// round-trip over the shared fixtures is stable:
// render(parse(render(parse(x)))) === render(parse(x)) for every
// libs/testdata/markdown/*.md (see tests/markdown.test.ts)
````

## `src/index.ts`

The public surface: `error.ts` + `domain.ts` + `application.ts` re-exports, `adapters` namespace, and the `MicromarkParser` named export.
