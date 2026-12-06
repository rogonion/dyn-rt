//! Shared helpers for the markdown module's test suites (ADR 0009).

use dyn_rt_markdown::adapters::PulldownCmarkParser;
use dyn_rt_markdown::domain::MarkdownParser;

/// The adapter under test.
pub fn parser() -> PulldownCmarkParser {
    PulldownCmarkParser
}

/// Renders a document to markdown (via the adapter under test).
pub fn render(doc: &dyn_rt_markdown::domain::Document) -> String {
    parser().render(doc).expect("render")
}

/// Parses markdown into a Document (via the adapter under test).
pub fn parse(text: &str) -> dyn_rt_markdown::domain::Document {
    parser().parse(text).expect("parse")
}
