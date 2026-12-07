//! Directive extraction and the stateful [`DirectiveManager`] (ADR 0018): a
//! comrak-markdown `PostProcessor` collects every tagged fenced block of a code
//! cell in document order; the manager keeps that state and offers iterator +
//! structured-query access (first/next/count via `Iterator`, plus
//! domain/path/query filters).

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor};
use dyn_rt_reflect::Reflect;

use crate::domain::{Directive, DirectiveQuery, parse_code_info};
use crate::error::MdDirectivesError;

/// The `PostProcessor` collecting a code cell's [`Directive`]s in document order.
/// The info-string tag on a fenced block is the true determiner; the
/// `<!--dynrt-directive-->` HTML comment is an optional annotation.
#[derive(Debug, Default)]
pub struct DirectiveCollector {
    /// The collected directives, in document order.
    pub directives: Vec<Directive>,
}

impl PostProcessor for DirectiveCollector {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        let data = node.data.borrow();
        if let NodeValue::CodeBlock(block) = &data.value {
            if let Some((format, key)) = parse_code_info(&block.info) {
                self.directives.push(Directive {
                    key,
                    format,
                    value: block.literal.trim_end().to_string(),
                });
            }
        }
    }
}

/// Parses `code` (a code cell's markdown) and runs `f` with the AST root and the
/// extracted directives. The arena stays alive for the whole call.
pub fn with_parsed_directives<R>(
    parser: &dyn MarkdownParser,
    code: &str,
    f: impl for<'a> FnOnce(&'a AstNode<'a>, &[Directive]) -> R,
) -> Result<R, MdDirectivesError> {
    let arena: Arena<AstNode> = Arena::new();
    let mut collector = DirectiveCollector::default();
    let root = dyn_rt_comrak_markdown::application::parse_with(
        parser,
        &arena,
        code,
        &mut [&mut collector],
    )
    .map_err(|err| MdDirectivesError::Markdown {
        message: err.to_string(),
    })?;
    Ok(f(root, &collector.directives))
}

/// Parses `code` and extracts its directives (AST dropped; use
/// [`with_parsed_directives`] when the AST itself is needed).
pub fn extract_directives(code: &str) -> Result<Vec<Directive>, MdDirectivesError> {
    with_parsed_directives(&ComrakParser::new(), code, |_root, directives| {
        directives.to_vec()
    })
}

/// The stateful directive set of one code cell: parse once, query many times.
#[derive(Debug, Default, Clone)]
pub struct DirectiveManager {
    directives: Vec<Directive>,
}

impl DirectiveManager {
    /// Parse a code cell's markdown into a manager.
    pub fn from_code(code: &str) -> Result<Self, MdDirectivesError> {
        Ok(Self::from_directives(extract_directives(code)?))
    }

    pub fn from_directives(directives: Vec<Directive>) -> Self {
        DirectiveManager { directives }
    }

    /// All directives, in document order.
    pub fn directives(&self) -> &[Directive] {
        &self.directives
    }

    pub fn len(&self) -> usize {
        self.directives.len()
    }

    pub fn is_empty(&self) -> bool {
        self.directives.is_empty()
    }

    /// Iterate ALL directives (HOFs — filter/map/reduce/find/count/first/next —
    /// come from `Iterator`).
    pub fn iter(&self) -> DirectiveIter<'_> {
        DirectiveIter {
            inner: self.directives.iter(),
            preds: Vec::new(),
        }
    }

    /// Structured query: `manager.search(DirectiveQuery::new().domain("a.b"))`.
    pub fn search(&self, query: &DirectiveQuery) -> DirectiveIter<'_> {
        let q = query.clone();
        DirectiveIter {
            inner: self.directives.iter(),
            preds: vec![Box::new(move |d| q.matches(d))],
        }
    }

    /// Exact domain, first hit: `get("md-router-kernel.config")`.
    pub fn get(&self, domain: &str) -> Option<&Directive> {
        self.search(&DirectiveQuery::new().domain(domain)).next()
    }

    /// All directives whose domain starts with the dot-label `prefix`.
    pub fn by_domain_prefix(&self, prefix: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().domain_prefix(prefix))
    }

    /// All directives with the exact path (`"run"` for path ["run"]).
    pub fn by_path(&self, path: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().path(path))
    }

    /// All directives with query param `key` (any value when `value` is None).
    pub fn by_query(&self, key: &str, value: Option<&str>) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().param(key, value))
    }

    /// All directives of code-block type / payload format `format`
    /// (e.g. `by_format("toml")` — only toml directives).
    pub fn by_format(&self, format: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().format(format))
    }
}

/// A query predicate over a directive, used by [`DirectiveIter`]'s filters.
type DirectivePred<'a> = Box<dyn Fn(&Directive) -> bool + 'a>;

/// A lazy filtered iterator over a manager's directives.
pub struct DirectiveIter<'a> {
    inner: std::slice::Iter<'a, Directive>,
    preds: Vec<DirectivePred<'a>>,
}

impl<'a> Iterator for DirectiveIter<'a> {
    type Item = &'a Directive;

    fn next(&mut self) -> Option<&'a Directive> {
        self.inner.find(|d| self.preds.iter().all(|p| p(d)))
    }
}

impl Directive {
    /// The payload as a reflect tree, parsed as the directive's effective format
    /// via reflect's deser helpers (features toml/yaml/json).
    pub fn as_reflect(&self) -> Result<Box<dyn Reflect>, MdDirectivesError> {
        #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
        {
            dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(
                &self.format,
                &self.value,
                false,
            )
            .map_err(|err| MdDirectivesError::PayloadParse {
                format: self.format.clone(),
                message: err.to_string(),
            })
        }
        #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
        {
            Err(MdDirectivesError::PayloadParse {
                format: self.format.clone(),
                message: "no payload format feature enabled (toml/yaml/json)".to_string(),
            })
        }
    }
}
