//! Invoke-snippet parsing and argument resolution (ADR 0018/0019): the
//! `dynrt.rust-fn-kernel.invoke` fenced block's payload (toml primary, json /
//! yaml secondary) is parsed via reflect's deser helpers into a native tree;
//! arguments resolve recursively — `type = "value"` takes the literal from
//! the snippet, `type = "invocation"` calls another registered fn (nested
//! `arguments`) for the native value.

use dyn_rt_md_directive_old::application::with_parsed_directives;
use dyn_rt_md_directive_old::domain::Directive;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, as_sequence, box_reflect};

use crate::domain::kernel::{ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, INVOKE_KEY, InvokeSpec};
use crate::error::RustFnError;

use super::registry::FnRegistry;

/// Finds the invoke instruction in a cell's extracted directives (the
/// `dynrt.rust-fn-kernel.invoke` fenced block), if any.
pub fn find_invoke(directives: &[Directive]) -> Option<&Directive> {
    directives.iter().find(|d| d.key.domain == INVOKE_KEY)
}

/// Extracts the cell's invoke instruction from raw code markdown and parses
/// its payload as the declared format into an [`InvokeSpec`].
pub fn parse_invoke_code(
    parser: &dyn_rt_comrak_markdown::adapters::comrak::ComrakParser,
    code: &str,
) -> Result<InvokeSpec, RustFnError> {
    let directives = with_parsed_directives(parser, code, |_root, directives| directives.to_vec())
        .map_err(|err| RustFnError::Markdown {
            message: err.to_string(),
        })?;
    let directive = find_invoke(&directives).ok_or_else(|| RustFnError::InvokeParse {
        message: format!("no dynrt.{INVOKE_KEY} snippet in cell"),
    })?;
    parse_invoke(&directive.format, &directive.value)
}

/// Parses an invoke payload (`format` = toml/json/yaml) into an
/// [`InvokeSpec`]: requires a string `fn_name` and, when present, an
/// `arguments` table.
pub fn parse_invoke(format: &str, payload: &str) -> Result<InvokeSpec, RustFnError> {
    let tree = parse_snippet(format, payload)?;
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
    Ok(InvokeSpec { fn_name, arguments })
}

/// Parses a snippet payload as its declared format into a reflect tree
/// (normalized cross-format tree) via reflect's deser helpers.
pub fn parse_snippet(format: &str, payload: &str) -> Result<Box<dyn Reflect>, RustFnError> {
    #[cfg(any(feature = "toml", feature = "yaml", feature = "json"))]
    {
        dyn_rt_reflect::adapters::extensions::deser::from_str_by_format(format, payload, false)
            .map_err(|err| RustFnError::InvokeParse {
                message: err.to_string(),
            })
    }
    #[cfg(not(any(feature = "toml", feature = "yaml", feature = "json")))]
    {
        Err(RustFnError::InvokeParse {
            message: "no snippet format feature enabled (toml/yaml/json)".to_string(),
        })
    }
}

/// Resolves an `arguments` table into concrete argument values: each entry is
/// a table with `type` — `value` clones the literal `value` subtree,
/// `invocation` recursively resolves the nested `arguments` and calls the
/// registered `fn_name`. Returns the args map passed to the fn.
pub fn resolve_arguments(
    arguments: &dyn Reflect,
    registry: &FnRegistry,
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
                let nested_args = resolve_arguments(&*nested, registry)?;
                let value = registry.call(&fn_name, &nested_args)?;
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

/// Parses the invoke snippet and resolves its arguments against `registry`:
/// the full execution input, ready for `registry.call`.
pub fn resolve_invoke(
    spec: &InvokeSpec,
    registry: &FnRegistry,
) -> Result<(String, EntityMap), RustFnError> {
    let args = resolve_arguments(&*spec.arguments, registry)?;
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

/// Reads a string array field from a reflect map (helper for tests/metadata).
#[allow(dead_code)]
pub fn string_array(value: &dyn Reflect, key: &str) -> Vec<String> {
    as_map(value)
        .and_then(|m| m.reflect_get(&box_reflect(key.to_string())))
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| item.reflect_scalar_string())
                .collect()
        })
        .unwrap_or_default()
}
