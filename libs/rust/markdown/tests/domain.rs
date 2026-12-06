//! Data-driven suite for the markdown module's DOMAIN layer (ADR 0004/0009):
//! src/domain.rs — the AST types (kind_name, text_content) and the port's
//! default methods (parse = collect stream_blocks, render = concat
//! render_stream) exercised through a stub parser, so no adapter is needed.

use dyn_rt_markdown::domain::{Block, Document, Inline, ListItem, MarkdownParser, PostProcessor};
use dyn_rt_markdown::error::MarkdownError;
use dyn_rt_test_support::{TestReport, new_test_title};

/// A stub parser returning a fixed block sequence, to exercise the port's
/// default methods in isolation.
struct StubParser {
    blocks: Vec<Block>,
}

impl MarkdownParser for StubParser {
    fn stream_blocks<'a>(
        &'a self,
        _text: &'a str,
    ) -> Box<dyn Iterator<Item = Result<Block, MarkdownError>> + 'a> {
        Box::new(self.blocks.iter().cloned().map(Ok))
    }

    fn render_stream<'a>(
        &'a self,
        doc: &'a Document,
    ) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a> {
        Box::new(
            doc.blocks
                .iter()
                .map(|b| Ok(format!("<{}>", b.kind_name()))),
        )
    }
}

struct DomainCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! domain_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DomainCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

/// A default PostProcessor passes blocks through unchanged.
struct PassThrough;
impl PostProcessor for PassThrough {}

#[test]
fn domain_cases() {
    let test_data: Vec<DomainCase> = vec![
        domain_case!(
            || Block::FencedCode {
                info: "rust".to_string(),
                literal: "fn main() {}\n".to_string()
            }
            .kind_name()
            .to_string(),
            "fenced_code",
            test_title = "Block::kind_name names each variant"
        ),
        domain_case!(
            || {
                let inline = Inline::Strong(vec![
                    Inline::Text("a".to_string()),
                    Inline::Emphasis(vec![Inline::Text("b".to_string())]),
                    Inline::SoftBreak,
                ]);
                format!("{}|{}", inline.kind_name(), inline.text_content())
            },
            "strong|ab\n",
            test_title = "Inline::text_content flattens the tree (soft break = newline)"
        ),
        domain_case!(
            || {
                let stub = StubParser {
                    blocks: vec![
                        Block::Paragraph(vec![Inline::Text("hi".to_string())]),
                        Block::ThematicBreak,
                    ],
                };
                // default parse() collects stream_blocks
                let doc = MarkdownParser::parse(&stub, "ignored").unwrap();
                // default render() concats render_stream
                format!(
                    "{}|{}",
                    doc.blocks.len(),
                    MarkdownParser::render(&stub, &doc).unwrap()
                )
            },
            "2|<paragraph><thematic_break>",
            test_title = "port default methods: parse collects the stream, render concats it"
        ),
        domain_case!(
            || {
                let mut proc = PassThrough;
                let block = Block::List {
                    ordered: true,
                    start: 3,
                    items: vec![ListItem {
                        blocks: vec![Block::Paragraph(vec![Inline::Text("x".to_string())])],
                    }],
                };
                let out = proc.process_block(block);
                format!("{}", out.len())
            },
            "1",
            test_title = "default PostProcessor passes the block through"
        ),
        domain_case!(
            || {
                let doc = Document::new(vec![Block::HtmlBlock("<!-- c -->".to_string())]);
                doc.blocks[0].kind_name().to_string()
            },
            "html_block",
            test_title = "Document::new wraps the block vec"
        ),
    ];

    let mut report = TestReport::new(
        "domain_cases",
        "markdown domain AST + port defaults (src/domain.rs)",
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
