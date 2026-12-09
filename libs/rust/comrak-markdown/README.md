# dyn-rt-comrak-markdown

Markdown as a mutable tree AST — a general-purpose utility over comrak
(CommonMark 0.30 + GFM extensions): parse text into a tree, render it back,
stream the render per top-level block, and run post-processor hooks that can
read and rewrite the tree in place.

Features:

- the domain **is** comrak's tree (`AstNode` arena / `NodeValue`) — a deliberate
  ADR 0002 exception; the module adds ports on top
- ports: `MarkdownParser` (parse / render / render_stream), `PostProcessor`
  (the hook loop of `application::parse_with`)
- one adapter: `ComrakParser` (the crate this module is built on; BSD-2-Clause)
- use cases: the substrate for dyn-rt's markdown-directive machinery
  (`dyn-rt-md-directive` collects directives via a `PostProcessor`) and for
  the md-uri-router-kernel's stamp insertion / re-render

## Contents

- **domain**
  - [`src/domain.rs`](#srcdomainrs) — tree re-exports + `MarkdownParser` / `PostProcessor` ports
  - [`src/error.rs`](#srcerrorrs) — `MarkdownError`
- **adapters**
  - [`src/adapters/comrak.rs`](#srcadapterscomrakrs) — `ComrakParser`
- **application**
  - [`src/application.rs`](#srcapplicationrs) — `parse`, `render`, `render_stream`, `parse_with`

## `src/domain.rs`

The tree types (re-exported from comrak) and the two ports.

### `Arena`, `AstNode`, `Ast`, `NodeValue`, `NodeCodeBlock`, `NodeHtmlBlock`, `Document`

What they represent: comrak's arena-owned AST. `Document<'a> = AstNode<'a>` is
the root (`NodeValue::Document`). `NodeValue` covers all block/inline node
kinds; `NodeCodeBlock`/`NodeHtmlBlock` are the node payloads for fenced code
and html (used by the directive machinery). Purpose: the mutable tree that
parsers produce and hooks rewrite.

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeValue};

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let root = dyn_rt_comrak_markdown::application::parse(&parser, &arena, "# Hi\n\ntext\n").unwrap();
assert!(matches!(root.data.borrow().value, NodeValue::Document));
let kinds: Vec<String> = root
    .descendants()
    .map(|n| format!("{:?}", std::mem::discriminant(&n.data.borrow().value)))
    .collect();
assert!(kinds.len() >= 3); // document, heading, paragraph (+ text)
```

### `MarkdownParser` (port)

What it is: parse / render / render_stream over the arena tree. Purpose: swap
the markdown engine without touching callers. Default impl: `ComrakParser`.

#### usage

`parse(&parser, &arena, text) -> &AstNode`; `render(&parser, &arena, &root) ->
String`; `render_stream` yields one chunk per top-level block.

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, "# Title\n\npara *em*\n").unwrap();
let back = render(&parser, &arena, root).unwrap();
assert!(back.contains("# Title"));
assert!(back.contains("*em*"));
```

### `PostProcessor` (port)

What it is: the hook trait for `application::parse_with` — `process_node` runs
depth-first on every node and receives the arena, so hooks can read AND
rewrite the tree (append/insert/detach nodes). Purpose: generic AST
post-processing (directive collection, stamping, stripping) without the
parser knowing about it.

#### usage

Implement `PostProcessor`, pass `&mut [&mut dyn PostProcessor]` to `parse_with`.

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::parse_with;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor};

#[derive(Default)]
struct CodeBlockCounter {
    count: usize,
}
impl PostProcessor for CodeBlockCounter {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if matches!(node.data.borrow().value, NodeValue::CodeBlock(_)) {
            self.count += 1;
        }
    }
}

const F: &str = "\u{60}\u{60}\u{60}"; // three backticks, escaped so this doc's fences stay intact
let md = format!("text\n\n{F}rust\nlet x = 1;\n{F}\n\nmore\n\n{F}\nplain\n{F}\n");
let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let mut counter = CodeBlockCounter::default();
let root = parse_with(&parser, &arena, &md, &mut [&mut counter]).unwrap();
assert_eq!(counter.count, 2); // two fenced code blocks
assert!(matches!(root.data.borrow().value, NodeValue::Document));
```

## `src/error.rs`

`MarkdownError` — the module's closed `#[non_exhaustive]` error enum. Variants,
with when each occurs:

- `Parse { message }` — the markdown text could not be parsed
- `Render { message }` — an AST could not be rendered back to markdown
- `Adapter(…)` — the underlying engine (comrak) failed

#### example(s)

```rust
use dyn_rt_comrak_markdown::MarkdownError;
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::parse;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
// comrak is lenient; force an adapter-level error path via an empty arena render
let res = parse(&parser, &arena, "ok");
assert!(res.is_ok());
let _err_variant = |e: &MarkdownError| match e {
    MarkdownError::Parse { .. } => "parse",
    MarkdownError::Render { .. } => "render",
    MarkdownError::Adapter(_) => "adapter",
    _ => "other",
};
```

## `src/adapters/comrak.rs`

The only adapter — the module IS comrak's tree, this file is the engine.

### `ComrakParser`

What it is: the `MarkdownParser` impl over comrak. Constructors:

- `ComrakParser::new()` — CommonMark + all GFM extensions enabled
- `ComrakParser::commonmark()` — strict CommonMark, no extensions
- `ComrakParser::with_options(Options)` — full control

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser};

use dyn_rt_comrak_markdown::domain::NodeValue;

let parser = ComrakParser::new(); // GFM on: strikethrough parses as a node
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, "~~gone~~\n").unwrap();
assert!(root
    .descendants()
    .any(|n| matches!(n.data.borrow().value, NodeValue::Strikethrough)));

let strict = ComrakParser::commonmark();
let arena2: Arena<AstNode> = Arena::new();
let root2 = parse(&strict, &arena2, "~~gone~~\n").unwrap();
// strict CommonMark: no Strikethrough node, just text
assert!(!root2
    .descendants()
    .any(|n| matches!(n.data.borrow().value, NodeValue::Strikethrough)));
```

### `new_node`

What it is: allocates a fresh `AstNode` from a `NodeValue` (for hooks that
insert new nodes into the tree).

#### usage

`arena.alloc(new_node(NodeValue::CodeBlock(...)))` inside a `PostProcessor`.

## `src/application.rs`

The primary functions.

### `parse`

What: `parse(&parser, &arena, text) -> Result<&AstNode, MarkdownError>` — the
plain parse use case.

#### example(s)

See `MarkdownParser` above.

### `parse_with`

What: `parse_with(&parser, &arena, text, &mut [&mut procs])` — parse, then run
every `PostProcessor` depth-first over the tree (hooks may rewrite it), return
the (possibly rewritten) root. Purpose: the extension point for directive
collection, stamping, etc.

#### example(s)

See `PostProcessor` above.

### `render` / `render_stream`

What: render the tree back to markdown; `render_stream` yields one chunk per
top-level block (each subtree deep-cloned into a scratch arena).

#### example(s)

```rust
use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render, render_stream};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let root = parse(&parser, &arena, "# A\n\nfirst\n\n# B\n\nsecond\n").unwrap();
let whole = render(&parser, &arena, root).unwrap();
assert!(whole.contains("# A") && whole.contains("# B"));
let chunks: Vec<String> = render_stream(&parser, &arena, root)
    .collect::<Result<Vec<_>, _>>()
    .unwrap();
assert_eq!(chunks.len(), 4); // heading, para, heading, para
```

---

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
