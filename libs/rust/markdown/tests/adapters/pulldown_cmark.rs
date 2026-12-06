//! Data-driven suite for the markdown module's PULLDOWN-CMARK ADAPTER
//! (ADR 0004/0009): src/adapters/pulldown_cmark.rs — the event<->AST mapping
//! for the core CommonMark constructs (headings, fenced/indented code, HTML
//! blocks incl. comments, block quotes, lists, inline emphasis/strong/
//! code/links/images, breaks, thematic breaks) and render round-trips.

use super::common::{parse, render};
use dyn_rt_markdown::domain::{Block, Document, Inline};
use dyn_rt_test_support::{TestReport, new_test_title};

struct AdapterCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! adapter_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        AdapterCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn pulldown_cmark_cases() {
    let test_data: Vec<AdapterCase> = vec![
        adapter_case!(
            || {
                let doc = parse("### Deep\n");
                match &doc.blocks[0] {
                    Block::Heading { level, inlines } => {
                        format!("{level}|{}", inlines[0].text_content())
                    }
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "3|Deep",
            test_title = "ATX heading maps to Heading with level + inlines"
        ),
        adapter_case!(
            || {
                let doc = parse("<!-- dynrt:kernel {\"id\":\"fn\"} -->\n");
                match &doc.blocks[0] {
                    Block::HtmlBlock(raw) => raw.trim().to_string(),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "<!-- dynrt:kernel {\"id\":\"fn\"} -->",
            test_title = "HTML comment block is preserved verbatim in the AST"
        ),
        adapter_case!(
            || {
                let doc = parse("text <!-- inline --> more\n");
                match &doc.blocks[0] {
                    Block::Paragraph(inlines) => inlines
                        .iter()
                        .map(|i| i.kind_name())
                        .collect::<Vec<_>>()
                        .join(","),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "text,html,text",
            test_title = "inline HTML comment maps to Inline::Html between texts"
        ),
        adapter_case!(
            || {
                let doc = parse("> quoted *text*\n>\n> more\n");
                match &doc.blocks[0] {
                    Block::BlockQuote(blocks) => {
                        format!("{}|{}", blocks.len(), blocks[0].kind_name())
                    }
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "2|paragraph",
            test_title = "block quote nests its paragraphs"
        ),
        adapter_case!(
            || {
                let doc = parse("1. one\n2. two\n");
                match &doc.blocks[0] {
                    Block::List {
                        ordered,
                        start,
                        items,
                    } => format!("{ordered}|{start}|{}", items.len()),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "true|1|2",
            test_title = "ordered list keeps start number"
        ),
        adapter_case!(
            || {
                let doc = parse("a `code` **b** *c* [l](https://x \"t\") ![i](img.png)\n");
                match &doc.blocks[0] {
                    Block::Paragraph(inlines) => inlines
                        .iter()
                        .map(|i| i.kind_name())
                        .collect::<Vec<_>>()
                        .join(","),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "text,code,text,strong,text,emphasis,text,link,text,image",
            test_title =
                "inline constructs map to their Inline variants (whitespace runs are Text nodes)"
        ),
        adapter_case!(
            || {
                let doc = parse("a  \nb\n");
                match &doc.blocks[0] {
                    Block::Paragraph(inlines) => inlines
                        .iter()
                        .map(|i| i.kind_name())
                        .collect::<Vec<_>>()
                        .join(","),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "text,hard_break,text",
            test_title = "hard break (two trailing spaces) maps to HardBreak"
        ),
        adapter_case!(
            || {
                let doc = parse("---\n");
                doc.blocks[0].kind_name().to_string()
            },
            "thematic_break",
            test_title = "thematic break maps to ThematicBreak"
        ),
        adapter_case!(
            || {
                let doc = parse("    indented code\n");
                match &doc.blocks[0] {
                    Block::IndentedCode { literal } => literal.trim_end().to_string(),
                    other => format!("unexpected {}", other.kind_name()),
                }
            },
            "indented code",
            test_title = "indented code block maps to IndentedCode"
        ),
        adapter_case!(
            || render(&parse(
                "# T\n\npara with `code` and **strong**\n\n- a\n- b\n\n> q\n\n```py\nprint(1)\n```\n"
            )),
            "# T\n\npara with `code` and **strong**\n\n- a\n- b\n\n> q\n\n```py\nprint(1)\n```\n\n",
            test_title = "render(parse(x)) round-trips a mixed document"
        ),
        adapter_case!(
            || {
                // programmatic AST -> markdown
                let doc = Document::new(vec![
                    Block::Heading {
                        level: 2,
                        inlines: vec![Inline::Text("Hi".to_string())],
                    },
                    Block::Paragraph(vec![
                        Inline::Text("see ".to_string()),
                        Inline::Link {
                            dest: "https://x".to_string(),
                            title: None,
                            inlines: vec![Inline::Text("docs".to_string())],
                        },
                    ]),
                ]);
                render(&doc)
            },
            "## Hi\n\nsee [docs](https://x)\n\n",
            test_title = "render emits markdown from a programmatic AST"
        ),
    ];

    let mut report = TestReport::new(
        "pulldown_cmark_cases",
        "markdown pulldown-cmark adapter: event<->AST mapping + render (src/adapters/pulldown_cmark.rs)",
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
