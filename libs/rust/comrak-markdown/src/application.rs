//! comrak-markdown module application use cases over the domain ports:
//! `parse` / `render` / `render_stream`, and `parse_with` — the post-processor
//! loop: parse the text into a tree, then walk it depth-first running every
//! [`PostProcessor`] on each node (hooks can expand/rewrite the tree in
//! place). The module itself knows nothing about what the nodes mean.

use super::domain::{Arena, AstNode, MarkdownParser, PostProcessor};
use super::error::MarkdownError;

/// Parses `text` into a Document tree in `arena`.
pub fn parse<'a>(
    parser: &dyn MarkdownParser,
    arena: &'a Arena<AstNode<'a>>,
    text: &str,
) -> Result<&'a AstNode<'a>, MarkdownError> {
    parser.parse(arena, text)
}

/// Renders the tree rooted at `root` back to markdown text.
pub fn render<'a>(
    parser: &dyn MarkdownParser,
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
) -> Result<String, MarkdownError> {
    parser.render(arena, root)
}

/// Streaming render: one markdown chunk per top-level block of `root`.
pub fn render_stream<'a>(
    parser: &'a dyn MarkdownParser,
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a> {
    parser.render_stream(arena, root)
}

/// Parses `text` and runs `procs` over every node of the resulting tree,
/// depth-first, in hook order. Each hook may expand or rewrite nodes in
/// place (it receives the arena). Returns the (possibly rewritten) root.
pub fn parse_with<'a>(
    parser: &dyn MarkdownParser,
    arena: &'a Arena<AstNode<'a>>,
    text: &str,
    procs: &mut [&mut dyn PostProcessor],
) -> Result<&'a AstNode<'a>, MarkdownError> {
    let root = parser.parse(arena, text)?;
    walk(arena, root, procs);
    Ok(root)
}

/// Depth-first walk: run every hook on the node, then recurse into a
/// snapshot of its children (hooks may have added/removed children).
fn walk<'a>(
    arena: &'a Arena<AstNode<'a>>,
    node: &'a AstNode<'a>,
    procs: &mut [&mut dyn PostProcessor],
) {
    for proc in procs.iter_mut() {
        proc.process_node(arena, node);
    }
    let children: Vec<&'a AstNode<'a>> = node.children().collect();
    for child in children {
        walk(arena, child, procs);
    }
}
