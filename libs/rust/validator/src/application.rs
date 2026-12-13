//! dyn-rt-validator application: the pure walk logic (path enumeration, verdict
//! parsing) and the default validator fns. The stack-driving adapter lives in
//! `src/adapters/stack.rs`.

use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_fn_kernel::error::FnKernelError;
use dyn_rt_key_router_kernel::domain::kernel::type_key_of;
use dyn_rt_manipulation::adapters::get_str;
use dyn_rt_manipulation_kernel::domain::current_doc;
use dyn_rt_reflect::{EntityMap, Reflect, ReflectRef, box_reflect};

use crate::domain::{CURRENT_PATH_CTX_KEY, WalkConfig};
use crate::error::ValidatorError;

/// The default validator fn: the value at the current path has the expected
/// type key (`expect` arg). Returns a bool.
pub const FN_VALIDATOR_TYPE: &str = "validator.type";

/// The default validator fn: the current path exists in the document.
/// Returns a bool.
pub const FN_VALIDATOR_PRESENT: &str = "validator.present";

/// The default source fn: returns the ctx value stored under the `key` arg —
/// used as the invocation behind `Source::CtxKey` so a document the program
/// already stored in the shared `FnContext` becomes the document under
/// validation.
pub const FN_CTX_SOURCE: &str = "validator.ctx_source";

/// Registers the default validator fns on `registry` (replacing same-named
/// entries). Validator fns read the path under validation from
/// `ctx["validator.current_path"]` and the document from the manipulation doc
/// (`ctx["manipulation.doc"]`), and return a bool verdict.
pub fn register_default_validators(registry: &dyn FnRegistry) {
    register_fn(registry, FN_VALIDATOR_TYPE, |args, ctx| {
        let expect = args
            .get("expect")
            .and_then(|v| v.reflect_scalar_string())
            .ok_or_else(|| FnKernelError::ArgError {
                message: "argument 'expect' is required and must be a string".to_string(),
            })?;
        let path = current_path(ctx).ok_or_else(|| FnKernelError::CtxError {
            message: format!("ctx key '{CURRENT_PATH_CTX_KEY}' is not set"),
        })?;
        let doc = current_doc(ctx);
        let matches = get_str(&*doc, &path).map_err(|err| FnKernelError::FnFailed {
            name: FN_VALIDATOR_TYPE.to_string(),
            message: err.to_string(),
        })?;
        let Some(value) = matches.first() else {
            return Err(FnKernelError::FnFailed {
                name: FN_VALIDATOR_TYPE.to_string(),
                message: format!("no value at path {path}"),
            });
        };
        Ok(box_reflect(type_key_of(*value) == expect))
    });
    register_fn(registry, FN_VALIDATOR_PRESENT, |_args, ctx| {
        let path = current_path(ctx).ok_or_else(|| FnKernelError::CtxError {
            message: format!("ctx key '{CURRENT_PATH_CTX_KEY}' is not set"),
        })?;
        let doc = current_doc(ctx);
        let matches = get_str(&*doc, &path).map_err(|err| FnKernelError::FnFailed {
            name: FN_VALIDATOR_PRESENT.to_string(),
            message: err.to_string(),
        })?;
        Ok(box_reflect(!matches.is_empty()))
    });
    register_fn(registry, FN_CTX_SOURCE, |args, ctx| {
        let key = args
            .get("key")
            .and_then(|v| v.reflect_scalar_string())
            .ok_or_else(|| FnKernelError::ArgError {
                message: "argument 'key' is required and must be a string".to_string(),
            })?;
        ctx.get(&key).ok_or_else(|| FnKernelError::FnFailed {
            name: FN_CTX_SOURCE.to_string(),
            message: format!("no ctx value under key '{key}'"),
        })
    });
}

/// The path under validation, read from the ctx.
fn current_path(ctx: &FnContext) -> Option<String> {
    ctx.get(CURRENT_PATH_CTX_KEY)
        .and_then(|v| v.reflect_scalar_string())
}

/// A wire-level summary of one execute outcome (strings only, so the verdict
/// parsing stays pure and testable without protocol types).
#[derive(Debug, Clone, Default)]
pub struct OutcomeSummary {
    pub status: String,
    pub results: Vec<String>,
    pub error: Option<String>,
}

/// The verdict of one executed rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail(String),
}

/// Parses a wire outcome into a verdict: an error broadcast is a failure carrying
/// the error text; otherwise the (last) execute_result must be a bool —
/// `true` passes, `false` fails with a generic message; anything else (or no
/// result at all) is a [`ValidatorError::BadVerdict`].
pub fn verdict_of(path: &str, summary: &OutcomeSummary) -> Result<Verdict, ValidatorError> {
    if let Some(error) = &summary.error {
        return Ok(Verdict::Fail(error.clone()));
    }
    match summary.results.last() {
        Some(text) if text == "true" => Ok(Verdict::Pass),
        Some(text) if text == "false" => Ok(Verdict::Fail("validator returned false".to_string())),
        Some(other) => Err(ValidatorError::BadVerdict {
            path: path.to_string(),
            message: format!("execute_result is not a bool verdict: {other:?}"),
        }),
        None => Err(ValidatorError::BadVerdict {
            path: path.to_string(),
            message: format!("status {} with no execute_result", summary.status),
        }),
    }
}

/// Enumerates the paths to validate: `config.paths` verbatim when given,
/// otherwise a walk of `doc` starting at `config.root` (default `$`),
/// pushing container paths too unless `leaves_only`.
pub fn walk_paths(doc: &dyn Reflect, config: &WalkConfig) -> Vec<String> {
    if let Some(paths) = &config.paths {
        return paths.clone();
    }
    let root = config.root.clone().unwrap_or_else(|| "$".to_string());
    let root_value: &dyn Reflect = if root == "$" {
        doc
    } else {
        // resolve the root in-process (read-only — this is not execution)
        match get_str(doc, &root) {
            Ok(matches) => matches.first().copied().unwrap_or(doc),
            Err(_) => doc,
        }
    };
    let mut out = Vec::new();
    walk_node(root_value, &root, config.leaves_only, &mut out);
    out
}

/// Recursive walk step: maps descend by key, sequences by index, everything
/// else is a leaf. (Recursion mirrors the document's own structure.)
fn walk_node(value: &dyn Reflect, prefix: &str, leaves_only: bool, out: &mut Vec<String>) {
    match value.reflect_ref() {
        ReflectRef::Map(map) => {
            if !leaves_only {
                out.push(prefix.to_string());
            }
            for (key, child) in map.reflect_iter() {
                let key = key
                    .reflect_scalar_string()
                    .unwrap_or_else(|| key.reflect_stable_string());
                let segment = if is_simple_key(&key) {
                    format!("{prefix}.{key}")
                } else {
                    format!("{prefix}[\"{key}\"]")
                };
                walk_node(child, &segment, leaves_only, out);
            }
        }
        ReflectRef::Sequence(seq) => {
            if !leaves_only {
                out.push(prefix.to_string());
            }
            for (i, child) in seq.reflect_iter().enumerate() {
                walk_node(child, &format!("{prefix}[{i}]"), leaves_only, out);
            }
        }
        _ => out.push(prefix.to_string()),
    }
}

/// Whether a map key is safe for the dot form (`$.key`).
fn is_simple_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Helper for tests/drivers: build the EntityMap args for a validator fn call.
pub fn validator_args(path: &str, extra: &[(&str, Box<dyn Reflect>)]) -> EntityMap {
    let mut args = EntityMap::new();
    args.insert("path", box_reflect(path.to_string()));
    for (k, v) in extra {
        args.insert(k, v.reflect_clone());
    }
    args
}
