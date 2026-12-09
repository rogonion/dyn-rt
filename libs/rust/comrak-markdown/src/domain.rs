//! comrak-markdown module domain: **comrak's own AST is the domain**
//! (deliberate ADR 0002 exception, user-authorized) — the `AstNode` arena tree
//! and `NodeValue` vocabulary, re-exported here so consumers never name comrak
//! directly. On top of the AST this module defines its ports:
//! [`MarkdownParser`] (parse / render / streaming render) and
//! [`PostProcessor`] (the hook loop over the parsed tree).
//!
//! The module is a GENERAL-PURPOSE markdown utility: it knows nothing about
//! dyn-rt directives or notebooks — post-processors interpret the tree.

pub use comrak::nodes::{Ast, AstNode, NodeCodeBlock, NodeHtmlBlock, NodeValue};
pub use comrak::{Arena, ExtensionOptions as ComrakExtensionOptions, Options as ComrakOptions};

use super::error::MarkdownError;

/// A parsed markdown document: the root `AstNode` (`NodeValue::Document`)
/// living in a caller-owned arena.
pub type Document<'a> = AstNode<'a>;

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/// PORT: a markdown parser/renderer over the tree AST. The implementation
/// lives in `adapters/comrak.rs` (the crate this module is built on).
///
/// The arena owns the nodes: `parse` allocates the tree in the caller's arena
/// and returns the root; `render`/`render_stream` need the same arena
/// (comrak's formatter takes it).
pub trait MarkdownParser {
    /// Parses `text` into a Document tree allocated in `arena`.
    fn parse<'a>(
        &self,
        arena: &'a Arena<AstNode<'a>>,
        text: &str,
    ) -> Result<&'a AstNode<'a>, MarkdownError>;

    /// Renders the tree rooted at `root` back to CommonMark markdown text.
    fn render<'a>(
        &self,
        arena: &'a Arena<AstNode<'a>>,
        root: &'a AstNode<'a>,
    ) -> Result<String, MarkdownError>;

    /// Streaming render: yields the markdown text of each TOP-LEVEL block of
    /// `root` as its own chunk (each subtree is deep-cloned into a scratch
    /// arena and formatted separately).
    fn render_stream<'a>(
        &'a self,
        arena: &'a Arena<AstNode<'a>>,
        root: &'a AstNode<'a>,
    ) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a>;
}

/// PORT: a post-processor hook for the parse loop
/// ([`crate::application::parse_with`]). Hooks run depth-first over every
/// node of the parsed tree and receive the arena, so they can read AND
/// expand/rewrite the tree in place (append children, insert siblings,
/// detach nodes).
pub trait PostProcessor {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, _node: &'a AstNode<'a>) {}
}
