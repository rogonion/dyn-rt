//! Extraction and the Iterator-first collection (ADR 0018/0019): a comrak
//! `PostProcessor` collects a code cell's directives in document order into a
//! `Directives` set, whose entire query surface returns the lazy
//! [`DirectiveIter`] — an `Iterator`, so the higher-order functions
//! (`filter`/`map`/`reduce`/`find`/`count`/`next`/`collect`/…) are the primary
//! API, no separate manager layer.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, MarkdownParser, NodeValue, PostProcessor};
use dyn_rt_reflect::Reflect;

use crate::domain::{Directive, DirectiveQuery, parse_code_info};
use crate::error::MdDirectiveError;

/// The `PostProcessor` collecting a code cell's [`Directive`]s in document
/// order. The info string is the true determiner: `<format> <absolute-URI>`
/// (spaced) or `<format>?<absolute-URI>` (url-like).
#[derive(Debug, Default)]
pub struct DirectiveCollector {
    /// The collected directives, in document order.
    pub directives: Vec<Directive>,
}

impl PostProcessor for DirectiveCollector {
    fn process_node<'a>(&mut self, _arena: &'a Arena<AstNode<'a>>, node: &'a AstNode<'a>) {
        let data = node.data.borrow();
        if let NodeValue::CodeBlock(block) = &data.value {
            if let Some((format, uri)) = parse_code_info(&block.info) {
                let literal = block.literal.trim();
                self.directives.push(Directive {
                    uri,
                    format,
                    body: if literal.is_empty() {
                        None
                    } else {
                        Some(literal.to_string())
                    },
                });
            }
        }
    }
}

/// Parses `code` (a code cell's markdown) and runs `f` with the AST root and
/// the extracted [`Directives`]. The arena stays alive for the whole call.
pub fn with_parsed<R>(
    parser: &dyn MarkdownParser,
    code: &str,
    f: impl for<'a> FnOnce(&'a AstNode<'a>, &Directives) -> R,
) -> Result<R, MdDirectiveError> {
    let arena: Arena<AstNode> = Arena::new();
    let mut collector = DirectiveCollector::default();
    let root = dyn_rt_comrak_markdown::application::parse_with(
        parser,
        &arena,
        code,
        &mut [&mut collector],
    )?;
    Ok(f(root, &Directives::from_directives(collector.directives)))
}

/// Parses `code` and extracts its [`Directives`] (AST dropped; use
/// [`with_parsed`] when the AST itself is needed).
pub fn extract(code: &str) -> Result<Directives, MdDirectiveError> {
    with_parsed(&ComrakParser::new(), code, |_root, directives| {
        directives.clone()
    })
}

/// The directives of one code cell — the Iterator-first collection: `iter()`
/// and every query return the lazy [`DirectiveIter`].
#[derive(Debug, Default, Clone)]
pub struct Directives {
    directives: Vec<Directive>,
}

impl Directives {
    /// Parses a code cell's markdown into a set.
    pub fn from_code(code: &str) -> Result<Self, MdDirectiveError> {
        Ok(Self::from_directives(extract(code)?.directives))
    }

    pub fn from_directives(directives: Vec<Directive>) -> Self {
        Directives { directives }
    }

    /// All directives, in document order.
    pub fn as_slice(&self) -> &[Directive] {
        &self.directives
    }

    pub fn len(&self) -> usize {
        self.directives.len()
    }

    pub fn is_empty(&self) -> bool {
        self.directives.is_empty()
    }

    /// Iterate ALL directives (HOFs come from `Iterator`).
    pub fn iter(&self) -> DirectiveIter<'_> {
        DirectiveIter {
            inner: self.directives.iter(),
            pred: None,
        }
    }

    /// Structured query: `set.search(&DirectiveQuery::new().scheme("dynrt"))`.
    pub fn search(&self, query: &DirectiveQuery) -> DirectiveIter<'_> {
        let q = query.clone();
        DirectiveIter {
            inner: self.directives.iter(),
            pred: Some(Box::new(move |d| q.matches(d))),
        }
    }

    /// First directive targeting the absolute `uri` (scheme+authority+path;
    /// query/body ignored).
    pub fn get(&self, uri: &str) -> Option<&Directive> {
        match dyn_rt_uri::application::parse(uri) {
            Ok(dyn_rt_uri::domain::UriReference::Absolute(target)) => self
                .directives
                .iter()
                .find(|d| crate::domain::same_target(&d.uri, &target)),
            _ => None,
        }
    }

    /// All directives of scheme `scheme`.
    pub fn by_scheme(&self, scheme: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().scheme(scheme))
    }

    /// All directives with the exact authority (`host:port` / `user@host:port`).
    pub fn by_authority(&self, authority: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().authority(authority))
    }

    /// All directives whose authority host starts with the dot-label `prefix`.
    pub fn by_authority_prefix(&self, prefix: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().authority_prefix(prefix))
    }

    /// All directives with the single-segment path `path`.
    pub fn by_path(&self, path: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().path(path))
    }

    /// All directives with URI query param `key` (any value when `value` is None).
    pub fn by_query(&self, key: &str, value: Option<&str>) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().param(key, value))
    }

    /// All directives of code-block type / content type `format`.
    pub fn by_format(&self, format: &str) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().format(format))
    }

    /// Payload directives only (`true`) or pure-URI directives only (`false`).
    pub fn with_body(&self, has_body: bool) -> DirectiveIter<'_> {
        self.search(&DirectiveQuery::new().has_body(has_body))
    }
}

impl<'a> IntoIterator for &'a Directives {
    type Item = &'a Directive;
    type IntoIter = DirectiveIter<'a>;

    fn into_iter(self) -> DirectiveIter<'a> {
        self.iter()
    }
}

/// A query predicate over a directive.
type DirectivePred<'a> = Box<dyn Fn(&Directive) -> bool + 'a>;

/// A lazy filtered iterator over a `Directives` set — the query result type.
/// All `Iterator` HOFs (`filter`/`map`/`reduce`/`find`/`count`/`next`/…) apply
/// directly.
pub struct DirectiveIter<'a> {
    inner: std::slice::Iter<'a, Directive>,
    pred: Option<DirectivePred<'a>>,
}

impl<'a> Iterator for DirectiveIter<'a> {
    type Item = &'a Directive;

    fn next(&mut self) -> Option<&'a Directive> {
        match &self.pred {
            Some(pred) => self.inner.find(|d| pred(d)),
            None => self.inner.next(),
        }
    }
}

impl Directive {
    /// The body as a reflect tree, parsed as the declared `format` via reflect's
    /// deser helpers (features toml/yaml/json). `Ok(None)` for a pure-URI
    /// directive (no body).
    pub fn body_reflect(&self) -> Result<Option<Box<dyn Reflect>>, MdDirectiveError> {
        let Some(body) = &self.body else {
            return Ok(None);
        };
        #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
        {
            dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(
                &self.format,
                body,
                false,
            )
            .map(Some)
            .map_err(|err| MdDirectiveError::PayloadParse {
                format: self.format.clone(),
                message: err.to_string(),
            })
        }
        #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
        {
            Err(MdDirectiveError::PayloadParse {
                format: self.format.clone(),
                message: "no payload format feature enabled (toml/yaml/json)".to_string(),
            })
        }
    }
}
