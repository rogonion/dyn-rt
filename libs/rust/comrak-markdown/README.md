# dyn-rt-comrak-markdown

Markdown as a **mutable tree AST** for dyn-rt, built on [comrak](https://crates.io/crates/comrak)
(BSD-2-Clause; CommonMark 0.30 + optional GFM extensions). The domain IS
comrak's AST — `AstNode` arena tree + `NodeValue` (deliberate ADR 0002
exception, user-authorized) — re-exported from `domain.rs` so consumers never
name comrak directly. On top of the AST, the crate defines its ports:
`MarkdownParser` (parse / render / streaming render) and `PostProcessor` (the
hook loop that reads and expands the parsed tree in place).

The module is a general-purpose markdown utility: it knows nothing about
dyn-rt directives or notebooks — post-processors interpret the tree (e.g. the
jupyter-server runtime, where code cells are markdown carrying directives).

```rust
use dyn_rt_comrak_markdown::adapters::ComrakParser;
use dyn_rt_comrak_markdown::{application, domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor}};

let parser = ComrakParser::new(); // ALL extensions on (GFM + more); ComrakParser::commonmark() for strict CommonMark
let arena: Arena<AstNode> = Arena::new();
let root = application::parse(&parser, &arena, "# Title\n\nHello *world*\n").unwrap();
let md = application::render(&parser, &arena, root).unwrap(); // round-trips via comrak's cm formatter

// post-processor hook loop over the parsed tree (hooks get the arena and can
// expand/rewrite nodes in place):
struct Upper;
impl PostProcessor for Upper {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if let NodeValue::Text(t) = &mut node.data.borrow_mut().value {
            *t = t.to_uppercase();
        }
    }
}
let mut upper = Upper;
let arena2: Arena<AstNode> = Arena::new();
let root = application::parse_with(&parser, &arena2, "hello\n", &mut [&mut upper]).unwrap();
```

Layers per ADR 0007: `src/domain.rs` (AST re-export + ports),
`src/application.rs` (`parse` / `render` / `render_stream` / `parse_with`),
`src/adapters/comrak.rs` (the `MarkdownParser` port — thin, since the domain
is comrak's; `ComrakParser::new()` enables ALL extensions, `commonmark()` is
strict CommonMark 0.30), `src/error.rs` (`MarkdownError`). Tests mirror the
layers under `tests/` (ADR 0004/0009) and read the shared conformance
fixtures in `libs/testdata/markdown/` (used by the TypeScript port too):
parse direction (markdown → AST shape + roundtrip) and render direction
(hand-built AST → byte-identical file).

Fidelity notes (comrak behaviors): setext headings keep a `setext` flag but
render as ATX; the CommonMark formatter emits fenced info strings with a
space (` ``` py `); reference-style links render resolved as inline
links.

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
