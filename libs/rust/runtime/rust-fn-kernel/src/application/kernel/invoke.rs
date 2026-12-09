//! Invoke/ctx directive parsing and argument resolution (ADR 0018/0019): the
//! cell's directives are extracted with `dyn-rt-md-directive`; payloads
//! (toml primary, json/yaml secondary) parse via reflect's deser helpers into
//! native trees. Arguments resolve recursively — `type = "value"` takes the
//! literal from the snippet, `type = "invocation"` calls another registered fn
//! (nested `arguments`) for the native value.

use dyn_rt_md_directive::application::Directives;
use dyn_rt_md_directive::domain::Directive;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, as_sequence, box_reflect};

use crate::domain::kernel::{ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, KERNEL_AUTHORITY};
use crate::error::RustFnError;

use super::registry::{FnContext, FnRegistry};

/// Finds the first directive addressed to this kernel (authority
/// `rust-fn-kernel`), if any.
pub fn find_our_directive(set: &Directives) -> Option<&Directive> {
    set.as_slice().iter().find(|d| {
        d.uri
            .authority
            .as_ref()
            .is_some_and(|a| a.host.to_uri_string() == KERNEL_AUTHORITY)
    })
}

/// The op path of a directive addressed to this kernel (`/invoke`,
/// `/ctx/set`, …), or `None` when the authority does not match.
pub fn op_path(directive: &Directive) -> Option<String> {
    let matches_authority = directive
        .uri
        .authority
        .as_ref()
        .is_some_and(|a| a.host.to_uri_string() == KERNEL_AUTHORITY);
    if matches_authority {
        Some(directive.uri.path.to_uri_string())
    } else {
        None
    }
}

/// Whether `path` is the invoke op (`/invoke`).
pub fn is_invoke_path(path: &str) -> bool {
    path == "/invoke"
}

/// Whether `path` is a ctx op (`/ctx/<op>` with op in `CTX_OPS`); returns the
/// op name.
pub fn ctx_op(path: &str) -> Option<&'static str> {
    let rest = path.strip_prefix("/ctx/")?;
    crate::domain::kernel::CTX_OPS
        .iter()
        .find(|op| **op == rest)
        .copied()
}

/// Parses an invoke directive's payload into an [`InvokeSpec`]: requires a
/// string `fn_name` and, when present, an `arguments` table.
pub fn parse_invoke(
    directive: &Directive,
) -> Result<crate::domain::kernel::InvokeSpec, RustFnError> {
    let tree = directive
        .body_reflect()
        .map_err(|err| RustFnError::InvokeParse {
            message: err.to_string(),
        })?
        .ok_or_else(|| RustFnError::InvokeParse {
            message: "invoke directive has no body".to_string(),
        })?;
    let map = as_map(&*tree).ok_or_else(|| RustFnError::InvokeParse {
        message: "invoke payload is not a table/map".to_string(),
    })?;
    let fn_name = map
        .reflect_get(&box_reflect("fn_name".to_string()))
        .and_then(|v| v.reflect_scalar_string())
        .ok_or_else(|| RustFnError::InvokeParse {
            message: "invoke payload lacks a string fn_name".to_string(),
        })?;
    let arguments = match map.reflect_get(&box_reflect("arguments".to_string())) {
        Some(args) => args.reflect_clone(),
        None => box_reflect(EntityMap::new()),
    };
    Ok(crate::domain::kernel::InvokeSpec { fn_name, arguments })
}

/// Parses a snippet payload as its declared format into a reflect tree
/// (normalized cross-format tree) via reflect's deser helpers.
pub fn parse_snippet(format: &str, payload: &str) -> Result<Box<dyn Reflect>, RustFnError> {
    dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, payload, false).map_err(
        |err| RustFnError::InvokeParse {
            message: err.to_string(),
        },
    )
}

/// Resolves an `arguments` table into concrete argument values: each entry is
/// a table with `type` — `value` clones the literal `value` subtree,
/// `invocation` recursively resolves the nested `arguments` and calls the
/// registered `fn_name`. Returns the args map passed to the fn.
pub fn resolve_arguments(
    arguments: &dyn Reflect,
    registry: &FnRegistry,
    ctx: &FnContext,
) -> Result<EntityMap, RustFnError> {
    let mut resolved = EntityMap::new();
    let map = as_map(arguments).ok_or_else(|| RustFnError::ArgError {
        message: "arguments is not a table".to_string(),
    })?;
    for (key, arg_table) in map.reflect_iter() {
        let arg_name = key
            .reflect_scalar_string()
            .ok_or_else(|| RustFnError::ArgError {
                message: "argument name is not a string".to_string(),
            })?;
        let table = as_map(arg_table).ok_or_else(|| RustFnError::ArgError {
            message: format!("argument '{arg_name}' is not a table"),
        })?;
        let kind = table
            .reflect_get(&box_reflect("type".to_string()))
            .and_then(|v| v.reflect_scalar_string())
            .ok_or_else(|| RustFnError::ArgError {
                message: format!("argument '{arg_name}' lacks a string type"),
            })?;
        match kind.as_str() {
            ARG_TYPE_VALUE => {
                let value = table
                    .reflect_get(&box_reflect("value".to_string()))
                    .ok_or_else(|| RustFnError::ArgError {
                        message: format!("value argument '{arg_name}' lacks a value"),
                    })?;
                // normalize the snippet's tree (serde_json::Value & co) into
                // native reflect values, so fns can downcast (get_str etc.)
                resolved.insert(&arg_name, to_native(value));
            }
            ARG_TYPE_INVOCATION => {
                let fn_name = table
                    .reflect_get(&box_reflect("fn_name".to_string()))
                    .and_then(|v| v.reflect_scalar_string())
                    .ok_or_else(|| RustFnError::ArgError {
                        message: format!("invocation argument '{arg_name}' lacks fn_name"),
                    })?;
                let nested = table
                    .reflect_get(&box_reflect("arguments".to_string()))
                    .map(|v| v.reflect_clone())
                    .unwrap_or_else(|| box_reflect(EntityMap::new()));
                let nested_args = resolve_arguments(&*nested, registry, ctx)?;
                let value = registry.call(&fn_name, &nested_args, ctx)?;
                resolved.insert(&arg_name, value);
            }
            other => {
                return Err(RustFnError::ArgError {
                    message: format!(
                        "argument '{arg_name}' has unknown type '{other}' (expected value|invocation)"
                    ),
                });
            }
        }
    }
    Ok(resolved)
}

/// Parses the invoke directive and resolves its arguments against `registry`:
/// the full execution input, ready for `registry.call`.
pub fn resolve_invoke(
    spec: &crate::domain::kernel::InvokeSpec,
    registry: &FnRegistry,
    ctx: &FnContext,
) -> Result<(String, EntityMap), RustFnError> {
    let args = resolve_arguments(&*spec.arguments, registry, ctx)?;
    Ok((spec.fn_name.clone(), args))
}

/// Normalizes a parsed snippet tree (e.g. `serde_json::Value`) into native
/// reflect values: scalars become `String` / `i64` / `f64` / `bool`, sequences
/// become `Vec<Box<dyn Reflect>>`, maps become `EntityMap`; anything else is
/// cloned as-is. This is what makes args truly native (downcastable) in fns.
pub fn to_native(value: &dyn Reflect) -> Box<dyn Reflect> {
    // numeric/bool BEFORE string: serde_json::Value::reflect_scalar_string
    // stringifies numbers/bools too, which would lose the native type
    if let Some(n) = value.reflect_scalar_i64() {
        return box_reflect(n);
    }
    if let Some(f) = value.reflect_scalar_f64() {
        return box_reflect(f);
    }
    if let Some(b) = value.reflect_scalar_bool() {
        return box_reflect(b);
    }
    if let Some(s) = value.reflect_scalar_string() {
        return box_reflect(s);
    }
    if let Some(seq) = as_sequence(value) {
        let items: Vec<Box<dyn Reflect>> = seq.reflect_iter().map(to_native).collect();
        return box_reflect(items);
    }
    if let Some(map) = as_map(value) {
        let mut out = EntityMap::new();
        for (k, v) in map.reflect_iter() {
            let key = k
                .reflect_scalar_string()
                .unwrap_or_else(|| k.reflect_stable_string());
            out.insert(&key, to_native(v));
        }
        return box_reflect(out);
    }
    value.reflect_clone()
}
