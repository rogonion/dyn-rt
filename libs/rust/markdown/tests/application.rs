//! Data-driven suite for the markdown module's APPLICATION layer (ADR 0004/0009):
//! src/application.rs — parse/render over the port, streaming passthrough, and
//! the parse_with post-processor loop (read + expand blocks mid-parse).

mod common;

use common::{parse, parser, render};
use dyn_rt_markdown::application;
use dyn_rt_markdown::domain::{Block, Inline, PostProcessor};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Expands every heading into two blocks (the heading + a marker paragraph):
/// demonstrates post-processor EXPANSION in the parse loop.
struct ExpandHeadings;
impl PostProcessor for ExpandHeadings {
    fn process_block(&mut self, block: Block) -> Vec<Block> {
        match block {
            Block::Heading { level, inlines } => vec![
                Block::Heading {
                    level,
                    inlines: inlines.clone(),
                },
                Block::Paragraph(vec![Inline::Text(format!("(h{level} seen)"))]),
            ],
            other => vec![other],
        }
    }
}

/// Drops HTML blocks (e.g. directive comments) from the output document.
struct NoHtml;
impl PostProcessor for NoHtml {
    fn process_block(&mut self, block: Block) -> Vec<Block> {
        if block.kind_name() == "html_block" {
            vec![]
        } else {
            vec![block]
        }
    }
}

struct AppCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! app_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AppCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn application_cases() {
    let test_data: Vec<AppCase> = vec![
        app_case!(
            || {
                let doc = parse("# Title\n\nHello *world*\n");
                format!("{}|{}", doc.blocks.len(), doc.blocks[1].kind_name())
            },
            "2|paragraph",
            test_title = "parse: heading + paragraph"
        ),
        app_case!(
            || {
                let doc = parse("# Title\n\nHello *world*\n");
                render(&doc)
            },
            "# Title\n\nHello *world*\n\n",
            test_title = "render round-trips a parsed document"
        ),
        app_case!(
            || {
                let doc = parse("```rust\nfn main() {}\n```\n");
                match &doc.blocks[0] {
                    Block::FencedCode { info, literal } => format!("{info}|{literal}"),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "rust|fn main() {}\n",
            test_title = "fenced code block keeps info string + literal"
        ),
        app_case!(
            || {
                let blocks: Vec<String> = application::stream_blocks(&parser(), "a\n\nb\n\n")
                    .map(|b| b.unwrap().kind_name().to_string())
                    .collect();
                blocks.join(",")
            },
            "paragraph,paragraph",
            test_title = "stream_blocks yields top-level blocks in order as they complete"
        ),
        app_case!(
            || {
                let doc = parse("a\n\nb\n\n");
                let chunks: Vec<String> = application::render_stream(&parser(), &doc)
                    .map(|c| c.unwrap())
                    .collect();
                format!("{}|{}", chunks.len(), chunks.concat())
            },
            "2|a\n\nb\n\n",
            test_title = "render_stream yields one chunk per block"
        ),
        app_case!(
            || {
                let mut expand = ExpandHeadings;
                let doc =
                    application::parse_with(&parser(), "# T\n\nx\n", &mut [&mut expand]).unwrap();
                let kinds: Vec<&str> = doc.blocks.iter().map(|b| b.kind_name()).collect();
                let marker = match &doc.blocks[1] {
                    Block::Paragraph(inlines) => inlines[0].text_content(),
                    _ => "<none>".to_string(),
                };
                format!("{}|{}", kinds.join(","), marker)
            },
            "heading,paragraph,paragraph|(h1 seen)",
            test_title = "parse_with: post-processor expands a heading into two blocks"
        ),
        app_case!(
            || {
                let mut no_html = NoHtml;
                let doc = application::parse_with(
                    &parser(),
                    "text\n\n<!-- dynrt:demo {} -->\n\nmore\n",
                    &mut [&mut no_html],
                )
                .unwrap();
                doc.blocks
                    .iter()
                    .map(|b| b.kind_name())
                    .collect::<Vec<_>>()
                    .join(",")
            },
            "paragraph,paragraph",
            test_title = "parse_with: post-processor drops html blocks (directive comments)"
        ),
        app_case!(
            || {
                let doc = parse("- a\n- b\n");
                match &doc.blocks[0] {
                    Block::List {
                        ordered,
                        start,
                        items,
                    } => format!("{ordered}|{start}|{}", items.len()),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "false|1|2",
            test_title = "unordered list parses with items"
        ),
    ];

    let mut report = TestReport::new(
        "application_cases",
        "markdown application: parse/render/stream/parse_with (src/application.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
        }
    }
    report.finish();
}
