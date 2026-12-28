//! key-router-kernel domain, lookup (ADR 0018/0019/0023): the
//! `dynrt://key-router-kernel/lookup` directive GRAMMAR — discovery
//! (`find_lookup_directive`, `is_lookup`), payload parsing into [`LookupRequest`]
//! (`parse_lookup`), resolution against the [`LookupRegistry`] port
//! (`resolve_lookup`), and AST injection of the resolved directive as a new
//! un-stamped fence (`inject_directive`).

use dyn_rt_comrak_markdown::domain::{Arena, AstNode, NodeCodeBlock, NodeValue};
use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::{Directive, parse_code_info, same_target};
use dyn_rt_reflect::{as_map, box_reflect};

use crate::domain::kernel::{HASHMAP_PROCESSOR, KERNEL_AUTHORITY, LookupKey, ResolvedDirective};
use crate::domain::processor::LookupRegistry;
use crate::error::KeyRouterError;

/// A parsed lookup directive payload: the processor `type` (default
/// `"hashmap"`) and the `key` (any reflect value, wrapped as a [`LookupKey`]).
#[derive(Debug, Clone)]
pub struct LookupRequest {
    pub processor_type: String,
    pub key: LookupKey,
}

/// Finds the first directive addressed to this kernel (authority
/// `key-router-kernel`), if any.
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

/// Parses the lookup directive's payload into a [`LookupRequest`]: `key`
/// (required, any reflect value) and optional `type` (string, default
/// `"hashmap"`).
pub fn parse_lookup(directive: &Directive) -> Result<LookupRequest, KeyRouterError> {
    let tree = directive
        .body_reflect()
        .map_err(|err| KeyRouterError::LookupParse {
            message: err.to_string(),
        })?
        .ok_or_else(|| KeyRouterError::LookupParse {
            message: "lookup directive has no body (needs key)".to_string(),
        })?;
    let map = as_map(&*tree).ok_or_else(|| KeyRouterError::LookupParse {
        message: "lookup payload is not a table".to_string(),
    })?;
    let key = map
        .reflect_get(&box_reflect("key".to_string()))
        .ok_or_else(|| KeyRouterError::LookupParse {
            message: "lookup payload lacks a key".to_string(),
        })?;
    let processor_type = map
        .reflect_get(&box_reflect("type".to_string()))
        .and_then(|v| v.reflect_scalar_string())
        .unwrap_or_else(|| HASHMAP_PROCESSOR.to_string());
    Ok(LookupRequest {
        processor_type,
        key: LookupKey::from_reflect(key.reflect_clone())?,
    })
}

/// Resolves the lookup directive against `registry` to the directive to
/// inject. `UnknownProcessor` for an unregistered `type`, `UnknownReference`
/// when no entry matches the key.
pub fn resolve_lookup(
    directive: &Directive,
    registry: &dyn LookupRegistry,
) -> Result<ResolvedDirective, KeyRouterError> {
    let request = parse_lookup(directive)?;
    if !registry.has_processor(&request.processor_type) {
        return Err(KeyRouterError::UnknownProcessor {
            processor_type: request.processor_type,
        });
    }
    registry
        .lookup(&request.processor_type, &request.key)?
        .ok_or_else(|| KeyRouterError::UnknownReference {
            key: request.key.stable_string(),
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

/// Injects `resolved` as a new fenced block right after `after`'s fence — the
/// injected directive is UN-stamped, so the router routes it on the next hop.
pub fn inject_directive<'a>(
    arena: &'a Arena<AstNode<'a>>,
    root: &'a AstNode<'a>,
    after: &Directive,
    resolved: &ResolvedDirective,
) -> Result<(), KeyRouterError> {
    let node = directive_node(root, after).ok_or_else(|| KeyRouterError::Markdown {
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
