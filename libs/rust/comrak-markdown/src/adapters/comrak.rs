//! The [`MarkdownParser`] port over comrak — the crate this module is built
//! on (the domain AST is comrak's, so this adapter is thin): parse via
//! `comrak::parse_document`, render via `comrak::format_commonmark`, and
//! streaming render by formatting each top-level block separately.

use std::cell::RefCell;

use comrak::arena_tree::Node;
use comrak::nodes::{Ast, AstNode, LineColumn, NodeValue};
use comrak::{Arena, Options};

use crate::domain::MarkdownParser;
use crate::error::MarkdownError;

/// The default parser/renderer adapter over comrak. Holds the comrak options
/// (extensions off by default = pure CommonMark; enable GFM etc. via
/// `with_options`).
#[derive(Debug, Clone)]
pub struct ComrakParser {
    pub options: Options<'static>,
}

impl Default for ComrakParser {
    fn default() -> Self {
        ComrakParser::new()
    }
}

impl ComrakParser {
    /// ALL extensions enabled (GFM tables/strikethrough/tasklists/autolinks
    /// plus footnotes, description lists, alerts, math, front matter, …) —
    /// the default, since dyn-rt cell markdown wants the full showcase.
    pub fn new() -> Self {
        ComrakParser {
            options: Options {
                extension: comrak::ExtensionOptions {
                    strikethrough: true,
                    tagfilter: false, // keep raw HTML (directives live in it)
                    table: true,
                    autolink: true,
                    tasklist: true,
                    superscript: true,
                    footnotes: true,
                    description_lists: true,
                    multiline_block_quotes: true,
                    alerts: true,
                    math_dollars: true,
                    math_code: true,
                    underline: true,
                    subscript: true,
                    spoiler: true,
                    greentext: true,
                    wikilinks_title_after_pipe: true,
                    wikilinks_title_before_pipe: true,
                    front_matter_delimiter: Some("---".to_string()),
                    ..Default::default()
                },
                ..Default::default()
            },
        }
    }

    /// Strict CommonMark 0.30 only (no extensions).
    pub fn commonmark() -> Self {
        ComrakParser {
            options: Options::default(),
        }
    }

    pub fn with_options(options: Options<'static>) -> Self {
        ComrakParser { options }
    }
}

impl MarkdownParser for ComrakParser {
    fn parse<'a>(
        &self,
        arena: &'a Arena<AstNode<'a>>,
        text: &str,
    ) -> Result<&'a AstNode<'a>, MarkdownError> {
        Ok(comrak::parse_document(arena, text, &self.options))
    }

    fn render<'a>(
        &self,
        _arena: &'a Arena<AstNode<'a>>,
        root: &'a AstNode<'a>,
    ) -> Result<String, MarkdownError> {
        let mut buf: Vec<u8> = Vec::new();
        comrak::format_commonmark(root, &self.options, &mut buf)
            .map_err(|err| MarkdownError::Adapter(err.into()))?;
        String::from_utf8(buf).map_err(|err| MarkdownError::Render {
            message: err.to_string(),
        })
    }

    fn render_stream<'a>(
        &'a self,
        _arena: &'a Arena<AstNode<'a>>,
        root: &'a AstNode<'a>,
    ) -> Box<dyn Iterator<Item = Result<String, MarkdownError>> + 'a> {
        let children: Vec<&'a AstNode<'a>> = root.children().collect();
        let chunks: Vec<Result<String, MarkdownError>> = children
            .iter()
            .map(|child| {
                // format each top-level block on its own: deep-clone it into
                // a scratch arena wrapped in a Document, then format
                let scratch: Arena<AstNode> = Arena::new();
                let doc_ast = root.data.borrow().clone();
                let doc = scratch.alloc(Node::new(RefCell::new(doc_ast)));
                doc.append(clone_subtree(&scratch, child));
                let mut buf: Vec<u8> = Vec::new();
                comrak::format_commonmark(doc, &self.options, &mut buf)
                    .map_err(|err| MarkdownError::Adapter(err.into()))?;
                String::from_utf8(buf).map_err(|err| MarkdownError::Render {
                    message: err.to_string(),
                })
            })
            .collect();
        Box::new(chunks.into_iter())
    }
}

/// Deep-clones a subtree into `arena` (reading `node` from its own arena).
fn clone_subtree<'s, 'p>(arena: &'s Arena<AstNode<'s>>, node: &'p AstNode<'p>) -> &'s AstNode<'s> {
    let cloned = arena.alloc(Node::new(RefCell::new(node.data.borrow().clone())));
    for child in node.children() {
        cloned.append(clone_subtree(arena, child));
    }
    cloned
}

/// AST node constructor for post-processors building nodes by hand.
pub fn new_node(value: NodeValue) -> Node<'static, RefCell<Ast>> {
    Node::new(RefCell::new(Ast::new(
        value,
        LineColumn { line: 0, column: 0 },
    )))
}
