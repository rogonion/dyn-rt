//! Lookup directive parsing, resolution and AST injection (ADR 0018/0019).

use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeCodeBlock, NodeValue};
use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::{Directive, parse_code_info, same_target};
use dyn_rt_reflect::{as_map, box_reflect};

use crate::domain::kernel::{KERNEL_AUTHORITY, ResolvedDirective};
use crate::error::JsonPathRouterError;

use super::registry::LookupRegistry;

/// Finds the first directive addressed to this kernel (authority
/// `jsonpath-router-kernel`), if any.
pub fn find_lookup_directive(set: &Directives) -> Option<&Directive> {
    set.as_slice().iter().find(|d| {
        d.uri
            .authority
            .as_ref()
            .is_some_and(|a| a.host.to_uri_string() == KERNEL_AUTHORITY)
    })
}

/// Whether `directive` is the lookup op (`/lookup`).
pub fn is_lookup(directive: &Directive) -> bool {
    directive
        .uri
        .authority
        .as_ref()
        .is_some_and(|a| a.host.to_uri_string() == KERNEL_AUTHORITY)
        && directive.uri.path.to_uri_string() == "/lookup"
}

/// Parses the lookup directive's payload and extracts the string `key`.
pub fn parse_lookup_key(directive: &Directive) -> Result<String, JsonPathRouterError> {
    let tree = directive
        .body_reflect()
        .map_err(|err| JsonPathRouterError::LookupParse {
            message: err.to_string(),
        })?
        .ok_or_else(|| JsonPathRouterError::LookupParse {
            message: "lookup directive has no body (needs key)".to_string(),
        })?;
    let map = as_map(&*tree).ok_or_else(|| JsonPathRouterError::LookupParse {
        message: "lookup payload is not a table".to_string(),
    })?;
    map.reflect_get(&box_reflect("key".to_string()))
        .and_then(|v| v.reflect_scalar_string())
        .ok_or_else(|| JsonPathRouterError::LookupParse {
            message: "lookup payload lacks a string key".to_string(),
        })
}

/// Resolves the lookup directive's `key` against `registry` to the directive
/// to inject. `UnknownReference` when no pattern matches.
pub fn resolve_lookup(
    directive: &Directive,
    registry: &LookupRegistry,
) -> Result<ResolvedDirective, JsonPathRouterError> {
    let key = parse_lookup_key(directive)?;
    registry
        .resolve(&key)?
        .ok_or_else(|| JsonPathRouterError::UnknownReference { key })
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

/// Injects `resolved` as a new fenced block right after `after`'s fence — the
/// injected directive is UN-stamped, so the router routes it on the next hop.
pub fn inject_directive<'a>(
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
    after: &Directive,
    resolved: &ResolvedDirective,
) -> Result<(), JsonPathRouterError> {
    let node = directive_node(root, after).ok_or_else(|| JsonPathRouterError::Markdown {
        message: format!(
            "lookup directive fence not found in AST: {}",
            after.uri.to_uri_string()
        ),
    })?;
    let resolved_node = arena.alloc(AstNode::from(NodeValue::CodeBlock(NodeCodeBlock {
        fenced: true,
        fence_char: b'`',
        fence_length: 3,
        fence_offset: 0,
        info: resolved.info(),
        literal: resolved.body.clone(),
    })));
    node.insert_after(resolved_node);
    Ok(())
}
