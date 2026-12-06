# dyn-rt-markdown

A general-purpose CommonMark utility for dyn-rt: parse markdown text into our
own AST (`domain::Document` / `Block` / `Inline`) and render it back, with
**streaming conversion** (`MarkdownParser::stream_blocks` / `render_stream`)
and a **post-processor hook loop** (`application::parse_with` +
`domain::PostProcessor`) that lets callers read and expand the AST as it is
parsed. The module knows nothing about dyn-rt directives or notebooks — it is
plain markdown; interpretation lives in consumers (e.g. the jupyter-server
runtime, where cell code is markdown carrying directives).

Layers per ADR 0002/0007: `src/domain.rs` (AST + ports, std-only),
`src/application.rs` (use cases), `src/adapters/pulldown_cmark.rs` (the
`pulldown-cmark` adapter behind the default `pulldown-cmark` feature — the only
third-party import, adapters only), `src/error.rs` (`MarkdownError`).

```rust
use dyn_rt_markdown::adapters::PulldownCmarkParser;
use dyn_rt_markdown::{application, domain::MarkdownParser};

let parser = PulldownCmarkParser;
let doc = application::parse(&parser, "# Title\n\nHello *world*\n").unwrap();
assert_eq!(doc.blocks[0].kind_name(), "heading");
let md = application::render(&parser, &doc).unwrap(); // round-trips

// streaming parse, with a post-processor that drops HTML blocks:
struct NoHtml;
impl dyn_rt_markdown::domain::PostProcessor for NoHtml {
    fn process_block(&mut self, block: dyn_rt_markdown::domain::Block) -> Vec<dyn_rt_markdown::domain::Block> {
        if block.kind_name() == "html_block" { vec![] } else { vec![block] }
    }
}
let mut no_html = NoHtml;
let doc = application::parse_with(&parser, "text\n\n<!-- comment -->\n", &mut [&mut no_html]).unwrap();
assert_eq!(doc.blocks.len(), 1);
```

Core CommonMark only (no extension options); fenced-code info strings and raw
HTML (incl. comments) round-trip. Render emits inline text raw (no
re-escaping of markdown punctuation inside parsed text).

Part of [dyn-rt](https://github.com/rogonion/dyn-rt). License: MIT (see LICENSE).
