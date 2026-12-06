//! Shared helpers for the comrak-markdown test suites (ADR 0009).

use dyn_rt_comrak_markdown::adapters::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue};

/// The adapter under test.
pub fn parser() -> ComrakParser {
    ComrakParser::new()
}

/// Reads a shared fixture from `libs/testdata/markdown/` (ADR 0004 tier 2;
/// shared with the TypeScript port for conformance) byte-identically.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/markdown/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Parses `text` into a tree in `arena` (adapter under test).
pub fn parse<'a>(arena: &'a Arena<AstNode<'a>>, text: &str) -> &'a AstNode<'a> {
    parser().parse(arena, text).expect("parse")
}

/// Renders a tree back to markdown (adapter under test).
pub fn render<'a>(arena: &'a Arena<AstNode<'a>>, root: &'a AstNode<'a>) -> String {
    parser().render(arena, root).expect("render")
}

/// The node's value kind name (for assertions).
pub fn kind(node: &AstNode) -> &'static str {
    match &node.data.borrow().value {
        NodeValue::Document => "document",
        NodeValue::Paragraph => "paragraph",
        NodeValue::Heading(_) => "heading",
        NodeValue::CodeBlock(_) => "code_block",
        NodeValue::HtmlBlock(_) => "html_block",
        NodeValue::BlockQuote => "block_quote",
        NodeValue::List(_) => "list",
        NodeValue::Item(_) => "item",
        NodeValue::ThematicBreak => "thematic_break",
        NodeValue::Table(_) => "table",
        NodeValue::Alert(_) => "alert",
        NodeValue::DescriptionList => "description_list",
        NodeValue::FootnoteDefinition(_) => "footnote_definition",
        NodeValue::Text(_) => "text",
        NodeValue::Code(_) => "code",
        NodeValue::HtmlInline(_) => "html_inline",
        NodeValue::SoftBreak => "soft_break",
        NodeValue::LineBreak => "line_break",
        NodeValue::Emph => "emph",
        NodeValue::Strong => "strong",
        NodeValue::Link(_) => "link",
        NodeValue::Image(_) => "image",
        _ => "other",
    }
}

/// The kinds of a node's children.
pub fn child_kinds<'a>(node: &'a AstNode<'a>) -> Vec<&'static str> {
    node.children().map(|c| kind(c)).collect()
}

/// Flattens the subtree's text content (Text/Code/HtmlInline literals).
pub fn text_of<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    collect_text(node, &mut out);
    out
}

fn collect_text<'a>(node: &'a AstNode<'a>, out: &mut String) {
    match &node.data.borrow().value {
        NodeValue::Text(t) => out.push_str(t),
        NodeValue::Code(c) => out.push_str(&c.literal),
        NodeValue::HtmlInline(h) => out.push_str(h),
        NodeValue::CodeBlock(c) => out.push_str(&c.literal),
        NodeValue::HtmlBlock(h) => out.push_str(&h.literal),
        NodeValue::SoftBreak | NodeValue::LineBreak => out.push('\n'),
        _ => {}
    }
    for child in node.children() {
        collect_text(child, out);
    }
}
