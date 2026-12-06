//! Markdown module application use cases over the domain ports: parse / render,
//! streaming passthrough, and the post-processor loop `parse_with` (read and
//! expand the AST as it is parsed — the module itself knows nothing about
//! what the blocks mean).

use super::domain::{Block, Document, MarkdownParser, PostProcessor};
use super::error::MarkdownError;

/// Parses `text` into a [`Document`] with `parser`.
pub fn parse(parser: &dyn MarkdownParser, text: &str) -> Result<Document, MarkdownError> {
    parser.parse(text)
}

/// Renders `doc` back to markdown text with `parser`.
pub fn render(parser: &dyn MarkdownParser, doc: &Document) -> Result<String, MarkdownError> {
    parser.render(doc)
}

/// Streaming parse: yields the top-level blocks as they complete.
pub fn stream_blocks<'a>(
    parser: &'a dyn MarkdownParser,
    text: &'a str,
) -> Box<dyn Iterator<Item = Result<Block, MarkdownError>> + 'a> {
    parser.stream_blocks(text)
}

/// Streaming render: yields the markdown text of each block of `doc`.
pub fn render_stream<'a>(
    parser: &'a dyn MarkdownParser,
    doc: &'a Document,
) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a> {
    parser.render_stream(doc)
}

/// Parses `text` while running `procs` over every top-level block as it
/// completes: each processor may expand one block into several, rewrite it, or
/// drop it (returning an empty vec). Processors run in order, each receiving
/// the output of the previous one.
pub fn parse_with(
    parser: &dyn MarkdownParser,
    text: &str,
    procs: &mut [&mut dyn PostProcessor],
) -> Result<Document, MarkdownError> {
    let mut blocks: Vec<Block> = Vec::new();
    for item in parser.stream_blocks(text) {
        let mut current = vec![item?];
        for proc in procs.iter_mut() {
            let mut next: Vec<Block> = Vec::new();
            for block in current.drain(..) {
                next.extend(proc.process_block(block));
            }
            current = next;
        }
        blocks.extend(current);
    }
    Ok(Document { blocks })
}
