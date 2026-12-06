//! Directive extraction (ADR 0018): the comrak-markdown `PostProcessor` that
//! walks a parsed code-cell tree and collects dyn-rt directives into an
//! ordered [`Directive`] list — from `<!-- dynrt:key value -->` HTML
//! comments (block or inline) and ```` ```dynrt.key ```` fenced blocks.

use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor};
use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::domain::kernel::{DIRECTIVE_INFO_PREFIX, DIRECTIVE_PREFIX, Directive};
use crate::error::SuperKernelError;

/// The `PostProcessor` collecting [`Directive`]s in document order.
#[derive(Debug, Default)]
pub struct DirectiveCollector {
    /// The collected directives, in the order their nodes appear in the tree.
    pub directives: Vec<Directive>,
}

impl PostProcessor for DirectiveCollector {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        let data = node.data.borrow();
        match &data.value {
            NodeValue::HtmlBlock(block) => {
                if let Some(directive) = parse_comment_directive(&block.literal) {
                    self.directives.push(directive);
                }
            }
            NodeValue::HtmlInline(literal) => {
                if let Some(directive) = parse_comment_directive(literal) {
                    self.directives.push(directive);
                }
            }
            NodeValue::CodeBlock(block) => {
                if let Some(key) = block.info.trim().strip_prefix(DIRECTIVE_INFO_PREFIX) {
                    let key = key.trim();
                    if !key.is_empty() {
                        self.directives.push(Directive {
                            key: key.to_string(),
                            value: block.literal.trim_end().to_string(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

/// Parses one HTML comment literal into a [`Directive`]: the literal must be
/// `<!-- dynrt:key value -->` (key and value separated by whitespace; the
/// value may itself contain spaces and may be empty).
pub fn parse_comment_directive(literal: &str) -> Option<Directive> {
    let trimmed = literal.trim();
    let inner = trimmed.strip_prefix("<!--")?.strip_suffix("-->")?;
    let inner = inner.trim().strip_prefix(DIRECTIVE_PREFIX)?;
    let (key, value) = match inner.split_once(char::is_whitespace) {
        Some((key, value)) => (key.trim(), value.trim()),
        None => (inner.trim(), ""),
    };
    if key.is_empty() {
        return None;
    }
    Some(Directive {
        key: key.to_string(),
        value: value.to_string(),
    })
}

/// Parses `code` (a code cell's markdown) and extracts its dyn-rt directives in
/// document order, via the comrak-markdown `parse_with` hook loop.
pub fn extract_directives(
    parser: &dyn MarkdownParser,
    code: &str,
) -> Result<Vec<Directive>, SuperKernelError> {
    let arena: Arena<AstNode> = Arena::new();
    let mut collector = DirectiveCollector::default();
    dyn_rt_comrak_markdown::application::parse_with(parser, &arena, code, &mut [&mut collector])?;
    Ok(collector.directives)
}

/// Folds an ordered directive list into an `EntityMap` (last occurrence of a
/// key wins) — the shape handlers receive.
pub fn directives_map(directives: &[Directive]) -> EntityMap {
    let mut map = EntityMap::new();
    for directive in directives {
        map.insert(&directive.key, box_reflect(directive.value.clone()));
    }
    map
}

/// Reads one directive value from the ordered list (last occurrence wins).
pub fn directive_value<'a>(directives: &'a [Directive], key: &str) -> Option<&'a str> {
    directives
        .iter()
        .rev()
        .find(|directive| directive.key == key)
        .map(|directive| directive.value.as_str())
}
