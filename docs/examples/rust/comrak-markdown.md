# Examples — `comrak-markdown` (Rust)

Module crate: `dyn-rt-comrak-markdown` (`libs/rust/comrak-markdown`). The
domain **is comrak's tree AST** (`AstNode` arena tree + `NodeValue`, re-exported
from `domain.rs` — deliberate ADR 0002 exception), with our ports on top:
`MarkdownParser` (parse / render / streaming render) and `PostProcessor` (the
hook loop over the parsed tree). General-purpose: the module knows nothing
about dyn-rt directives; consumers interpret the tree (e.g. the jupyter-server
runtime, where code cells are markdown carrying directives).

Built on [comrak](https://crates.io/crates/comrak) (BSD-2-Clause — attribution
in the repo root README's "Third-party licenses"). `ComrakParser::new()`
enables **ALL extensions by default** (GFM tables/strikethrough/tasklists/
autolinks plus footnotes, description lists, alerts, math, front matter, …);
`ComrakParser::commonmark()` is strict CommonMark 0.30, and
`with_options(...)` customizes. Conformance fixtures live in the shared
`libs/testdata/markdown/` directory (also used by the TypeScript port).

Every snippet below was executed against the current code.

## Parse into the tree, inspect, render back

```rust
use dyn_rt_comrak_markdown::adapters::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue};
use dyn_rt_comrak_markdown::application;

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let root = application::parse(&parser, &arena, "# Title\n\nHello *world*\n").unwrap();

// the tree: Document > [Heading, Paragraph]
let kids: Vec<&AstNode> = root.children().collect();
assert!(matches!(kids[0].data.borrow().value, NodeValue::Heading(_)));
assert!(matches!(kids[1].data.borrow().value, NodeValue::Paragraph));

// render back to CommonMark (comrak's own formatter) — round-trips
let md = application::render(&parser, &arena, root).unwrap();
assert_eq!(md, "# Title\n\nHello *world*\n");
```

## Streaming render — one markdown chunk per top-level block

```rust
# use dyn_rt_comrak_markdown::adapters::ComrakParser;
# use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser};
# use dyn_rt_comrak_markdown::application;
# let parser = ComrakParser::new();
# let arena: Arena<AstNode> = Arena::new();
# let root = application::parse(&parser, &arena, "a\n\nb\n\n").unwrap();
let chunks: Vec<String> = application::render_stream(&parser, &arena, root)
    .map(|c| c.unwrap())
    .collect();
assert_eq!(chunks, vec!["a\n".to_string(), "b\n".to_string()]);
```

## Post-processor hook loop — read and expand the tree in place

```rust
# use dyn_rt_comrak_markdown::adapters::ComrakParser;
# use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeValue, PostProcessor};
# use dyn_rt_comrak_markdown::application;
# use std::cell::RefCell;
# use comrak::arena_tree::Node;
# use comrak::nodes::{Ast, LineColumn};
use dyn_rt_comrak_markdown::domain::MarkdownParser;

// uppercase every Text node
struct Upper;
impl PostProcessor for Upper {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if let NodeValue::Text(t) = &mut node.data.borrow_mut().value {
            *t = t.to_uppercase();
        }
    }
}

// expand every heading into heading + marker paragraph
struct ExpandHeadings;
impl PostProcessor for ExpandHeadings {
    fn process_node<'a>(&mut self, arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        if let NodeValue::Heading(h) = &node.data.borrow().value {
            let level = h.level;
            let para = arena.alloc(Node::new(RefCell::new(Ast::new(
                NodeValue::Paragraph,
                LineColumn { line: 0, column: 0 },
            ))));
            para.append(arena.alloc(Node::new(RefCell::new(Ast::new(
                NodeValue::Text(format!("(h{level} seen)")),
                LineColumn { line: 0, column: 0 },
            )))));
            node.insert_after(para);
        }
    }
}

let parser = ComrakParser::new();
let arena: Arena<AstNode> = Arena::new();
let mut upper = Upper;
let mut expand = ExpandHeadings;
let root = application::parse_with(&parser, &arena, "# T\n\nhello\n", &mut [&mut expand, &mut upper]).unwrap();
// tree now: Heading, Paragraph("(h1 seen)" -> uppercased), Paragraph("HELLO")
assert_eq!(root.children().count(), 3);
let md = application::render(&parser, &arena, root).unwrap();
assert!(md.contains("HELLO"));
```

## HTML blocks/comments are first-class nodes (where dyn-rt directives will live)

```rust
# use dyn_rt_comrak_markdown::adapters::ComrakParser;
# use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue};
# use dyn_rt_comrak_markdown::application;
# let parser = ComrakParser::new();
# let arena: Arena<AstNode> = Arena::new();
let root = application::parse(&parser, &arena, "text\n\n<!-- dynrt:kernel {\"id\":\"fn\"} -->\n\nmore\n").unwrap();
let kinds: Vec<&str> = root
    .children()
    .map(|n| match &n.data.borrow().value {
        NodeValue::Paragraph => "paragraph",
        NodeValue::HtmlBlock(_) => "html_block",
        _ => "other",
    })
    .collect();
assert_eq!(kinds, ["paragraph", "html_block", "paragraph"]);
// the comment text is preserved verbatim:
let html = root.children().nth(1).unwrap();
match &html.data.borrow().value {
    NodeValue::HtmlBlock(h) => assert!(h.literal.contains("dynrt:kernel")),
    _ => unreachable!(),
}
```

## GFM extensions via options

```rust
# use dyn_rt_comrak_markdown::adapters::ComrakParser;
# use dyn_rt_comrak_markdown::domain::{Arena, AstNode, ComrakExtensionOptions, ComrakOptions, MarkdownParser, NodeValue};
# use dyn_rt_comrak_markdown::application;
let mut options = ComrakOptions::default();
options.extension = ComrakExtensionOptions {
    table: true,
    strikethrough: true,
    ..Default::default()
};
let parser = ComrakParser::with_options(options);
let arena: Arena<AstNode> = Arena::new();
let root = application::parse(&parser, &arena, "| a |\n|---|\n| ~~b~~ |\n").unwrap();
assert!(matches!(
    root.children().next().unwrap().data.borrow().value,
    NodeValue::Table(_)
));
```
