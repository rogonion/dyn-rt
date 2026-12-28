//! md-uri-router-kernel domain, directives (ADR 0018): directive extraction and
//! the in-band stamp helpers — building the stamp directive, reading stamps back
//! (targets / chains), finding the first UN-stamped directive (the routing
//! target), inserting the stamp into the AST right next to that directive
//! (html-comment boundary + stamp fence), re-rendering the cell, and stripping
//! stamped sections for downstream kernels that do not care about routing.
//!
//! These are domain-level because the composite [`crate::domain::kernel::UriRouterKernel`]
//! port's default `route_cell` flow drives them; the generic directive
//! machinery (absolute-URI-tagged fenced blocks) lives in `dyn-rt-md-directive`.

use dyn_rt_comrak_markdown::domain::MarkdownParser;
use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeCodeBlock, NodeHtmlBlock, NodeValue};
use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::{Directive, parse_code_info, same_target};
use dyn_rt_uri::domain::{Uri, UriReference};

use crate::domain::kernel::{STAMP_END_COMMENT, STAMP_START_COMMENT, stamp_uri};
use crate::error::MdUriRouterKernelError;

/// Parses `code` (a code cell's markdown) into its [`Directives`].
pub fn extract_cell(
    parser: &dyn MarkdownParser,
    code: &str,
) -> Result<Directives, MdUriRouterKernelError> {
    dyn_rt_md_directive::application::with_parsed(parser, code, |_root, set| set.clone())
        .map_err(MdUriRouterKernelError::from)
}

/// Builds the pure-URI stamp directive for a routed directive: address
/// `dynrt://md-uri-router-kernel/proxied-by`, query `chain=<ids>` (comma
/// separated, hop order) and `target=<the stamped directive's uri>`.
pub fn stamp_directive(chain: &[String], target: &Uri) -> Directive {
    let uri = Uri::builder()
        .scheme("dynrt")
        .authority_host("md-uri-router-kernel")
        .path_segments(&["proxied-by"])
        .query_param("chain", &chain.join(","))
        .query_param("target", &target.to_uri_string())
        .build()
        .expect("stamp uri is valid");
    Directive::pure(uri, "text")
}

/// Reads one query param of a parsed uri.
fn query_param(uri: &Uri, key: &str) -> Option<String> {
    dyn_rt_uri::application::query_pairs(uri)
        .ok()
        .flatten()?
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

/// All stamp directives in the cell (address `dynrt://md-uri-router-kernel/proxied-by`).
pub fn stamp_directives(set: &Directives) -> Vec<&Directive> {
    set.iter()
        .filter(|d| same_target(&d.uri, stamp_uri()))
        .collect()
}

/// The `target` params of all stamp directives — the URIs of the already
/// routed (stamped) directives.
pub fn stamp_targets(set: &Directives) -> Vec<String> {
    stamp_directives(set)
        .iter()
        .filter_map(|s| query_param(&s.uri, "target"))
        .collect()
}

/// The `chain` params of all stamp directives (proxy instance ids, hop order).
pub fn stamp_chains(set: &Directives) -> Vec<Vec<String>> {
    stamp_directives(set)
        .iter()
        .filter_map(|s| query_param(&s.uri, "chain"))
        .map(|chain| {
            chain
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .collect()
}

/// Whether `directive` is itself a stamp directive.
pub fn is_stamp_directive(directive: &Directive) -> bool {
    same_target(&directive.uri, stamp_uri())
}

/// Whether `directive` is already stamped (some stamp targets its uri).
pub fn is_stamped(directive: &Directive, set: &Directives) -> bool {
    let target = directive.uri.to_uri_string();
    stamp_targets(set).iter().any(|t| t == &target)
}

/// All un-stamped, non-stamp directives, in document order (HOFs apply — it's
/// an iterator). Stamp directives themselves never count as routing targets.
pub fn unstamped(set: &Directives) -> impl Iterator<Item = &Directive> {
    let targets = stamp_targets(set);
    set.as_slice().iter().filter(move |d| {
        !is_stamp_directive(d) && !targets.iter().any(|t| t == &d.uri.to_uri_string())
    })
}

/// The first un-stamped directive — the routing target. `None` when the cell
/// has no directive at all or every directive is stamped.
pub fn first_unstamped(set: &Directives) -> Option<&Directive> {
    unstamped(set).next()
}

/// Whether the cell has at least one non-stamp directive and ALL of them are
/// stamped (nothing left to route).
pub fn all_stamped(set: &Directives) -> bool {
    set.as_slice().iter().any(|d| !is_stamp_directive(d)) && unstamped(set).next().is_none()
}

/// One stamped directive paired with its stamp: the routed directive, the
/// stamp directive, the stamp's chain (proxy instance ids, hop order), and the
/// directive's `index` — its position in the cell's extracted directive vec
/// (the vec index IS the occurrence identity for duplicate uri+format tags).
#[derive(Debug, Clone)]
pub struct StampedDirective<'a> {
    /// The routed (now stamped) directive.
    pub directive: &'a Directive,
    /// Its stamp directive.
    pub stamp: &'a Directive,
    /// The stamp's chain.
    pub chain: Vec<String>,
    /// Position of `directive` in the cell's directive vec.
    pub index: usize,
}

/// Whether `directive`'s target equals the absolute `uri` string
/// (scheme+authority+path; query/fragment are data, not identity).
fn uri_matches(directive: &Directive, uri: &str) -> bool {
    match dyn_rt_uri::application::parse(uri) {
        Ok(UriReference::Absolute(target)) => same_target(&directive.uri, &target),
        _ => false,
    }
}

/// Un-stamped directives matching `uri` (scheme+authority+path) AND `format`
/// — lazy iterator, HOFs (`filter`/`map`/`find`/`count`/…) apply; pair with
/// `.enumerate()` when the position in the cell's directive vec matters.
pub fn unstamped_matching<'a>(
    set: &'a Directives,
    uri: &'a str,
    format: &'a str,
) -> impl Iterator<Item = &'a Directive> + 'a {
    unstamped(set).filter(move |d| d.format == format && uri_matches(d, uri))
}

/// Stamped directive blocks whose target `uri` and the stamped directive's
/// `format` both match — lazy iterator over [`StampedDirective`].
pub fn stamped_matching<'a>(
    set: &'a Directives,
    uri: &'a str,
    format: &'a str,
) -> impl Iterator<Item = StampedDirective<'a>> + 'a {
    stamped_directives(set)
        .filter(move |s| s.directive.format == format && uri_matches(s.directive, uri))
}

/// Iterator over the stamped directive blocks of a cell: each stamp directive
/// paired with the directive its `target` param points at (first occurrence of
/// that uri; the returned `index` disambiguates duplicates).
pub fn stamped_directives(set: &Directives) -> impl Iterator<Item = StampedDirective<'_>> {
    stamp_directives(set).into_iter().filter_map(|stamp| {
        let target = query_param(&stamp.uri, "target")?;
        let (index, directive) = set
            .as_slice()
            .iter()
            .enumerate()
            .find(|(_, d)| d.uri.to_uri_string() == target)?;
        let chain = query_param(&stamp.uri, "chain")
            .map(|c| {
                c.split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Some(StampedDirective {
            directive,
            stamp,
            chain,
            index,
        })
    })
}

/// Finds the AST node of `target`'s fenced block (first code block whose info
/// string parses to the same uri + format).
fn directive_node<'a>(root: &'a AstNode<'a>, target: &Directive) -> Option<&'a AstNode<'a>> {
    root.descendants().find(|node| {
        let data = node.data.borrow();
        matches!(&data.value, NodeValue::CodeBlock(block)
            if matches!(parse_code_info(&block.info), Some((format, uri))
                if format == target.format && same_target(&uri, &target.uri)))
    })
}

/// Inserts the stamp into the AST right next to `target`'s fence, wrapped in
/// the html-comment boundary:
/// `<!--dynrt-stamp-start-->` … target fence … stamp fence … `<!--dynrt-stamp-end-->`.
pub fn insert_stamp<'a>(
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
    target: &Directive,
    stamp: &Directive,
) -> Result<(), MdUriRouterKernelError> {
    let node = directive_node(root, target).ok_or_else(|| MdUriRouterKernelError::Markdown {
        message: format!(
            "target directive fence not found in AST: {}",
            target.uri.to_uri_string()
        ),
    })?;
    let stamp_node = arena.alloc(AstNode::from(NodeValue::CodeBlock(NodeCodeBlock {
        fenced: true,
        fence_char: b'`',
        fence_length: 3,
        fence_offset: 0,
        info: format!("{} {}", stamp.format, stamp.uri.to_uri_string()),
        literal: String::new(),
    })));
    let end_node = arena.alloc(AstNode::from(NodeValue::HtmlBlock(NodeHtmlBlock {
        block_type: 2, // CommonMark html block type 2: comment
        literal: STAMP_END_COMMENT.to_string(),
    })));
    let start_node = arena.alloc(AstNode::from(NodeValue::HtmlBlock(NodeHtmlBlock {
        block_type: 2,
        literal: STAMP_START_COMMENT.to_string(),
    })));
    node.insert_after(stamp_node);
    stamp_node.insert_after(end_node);
    node.insert_before(start_node);
    Ok(())
}

/// Renders the tree rooted at `root` back to markdown text.
pub fn render_cell<'a>(
    parser: &dyn MarkdownParser,
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
) -> Result<String, MdUriRouterKernelError> {
    dyn_rt_comrak_markdown::application::render(parser, arena, root)
        .map_err(MdUriRouterKernelError::from)
}

/// Parses `code`, detaches every stamped section (boundary comments, stamp
/// fences, and the stamped directive fences they target), and re-renders the
/// remaining markdown — for downstream kernels that want the cell without the
/// routing scaffolding.
pub fn strip_stamped(
    parser: &dyn MarkdownParser,
    code: &str,
) -> Result<String, MdUriRouterKernelError> {
    let arena: Arena<AstNode> = Arena::new();
    let root = dyn_rt_comrak_markdown::application::parse(parser, &arena, code)?;
    let set = extract_cell(parser, code)?;
    let targets = stamp_targets(&set);
    let nodes: Vec<&AstNode> = root.descendants().collect();
    for node in nodes {
        let mut detach = false;
        {
            let data = node.data.borrow();
            match &data.value {
                NodeValue::HtmlBlock(html) => {
                    detach = html.literal.contains("dynrt-stamp-start")
                        || html.literal.contains("dynrt-stamp-end");
                }
                NodeValue::CodeBlock(block) => {
                    if let Some((_format, uri)) = parse_code_info(&block.info) {
                        detach = same_target(&uri, stamp_uri())
                            || targets.iter().any(|t| {
                                matches!(dyn_rt_uri::application::parse(t), Ok(UriReference::Absolute(u)) if u == uri)
                            });
                    }
                }
                _ => {}
            }
        }
        if detach {
            node.detach();
        }
    }
    render_cell(parser, &arena, root)
}
