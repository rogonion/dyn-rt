//! dyn-rt-manipulation-kernel application: [`register_manipulation`] — the
//! `manipulation.*` fns registered into a shared fn-kernel
//! [`FnRegistry`]. Each fn is an ordinary registered fn
//! `Fn(&EntityMap args, &FnContext ctx) -> Result<Box<dyn Reflect>, FnKernelError>`
//! implemented over `dyn-rt-manipulation` (get/set/delete at a JSONPath).
//!
//! Arguments arrive already resolved by the fn-kernel: a `type = "value"`
//! literal is normalized to a native reflect value, a `type = "invocation"`
//! argument is the native value produced by calling another registered fn — so
//! `manipulation.set`'s `value` may be either, and native Rust types reach the
//! document through invocations (e.g. a ctx reader fn).

use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_fn_kernel::error::FnKernelError;
use dyn_rt_manipulation::adapters::{delete_str, get_str, set_str};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::domain::{
    DOC_CTX_KEY, FN_DELETE, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET, FN_SET, current_doc,
};

/// Registers every `manipulation.*` fn on `registry` (replacing same-named
/// entries). Call once per shared registry — e.g. the dyn-rt-stack does this
/// on its default fn registry, so every launched fn-kernel can run them.
pub fn register_manipulation(registry: &dyn FnRegistry) {
    register_fn(registry, FN_GET, manip_get);
    register_fn(registry, FN_SET, manip_set);
    register_fn(registry, FN_DELETE, manip_delete);
    register_fn(registry, FN_DOC_GET, manip_doc_get);
    register_fn(registry, FN_DOC_SET, manip_doc_set);
    register_fn(registry, FN_DOC_RESET, manip_doc_reset);
}

/// Reads a required string argument.
fn arg_str(args: &EntityMap, name: &str) -> Result<String, FnKernelError> {
    args.get(name)
        .and_then(|v| v.reflect_scalar_string())
        .ok_or_else(|| FnKernelError::ArgError {
            message: format!("argument '{name}' is required and must be a string"),
        })
}

/// Reads a required value argument (already resolved to a native reflect
/// value by the fn-kernel).
fn arg_value(args: &EntityMap, name: &str) -> Result<Box<dyn Reflect>, FnKernelError> {
    args.get(name)
        .map(|v| v.reflect_clone())
        .ok_or_else(|| FnKernelError::ArgError {
            message: format!("argument '{name}' is required"),
        })
}

/// Maps a manipulation failure to the fn-kernel's `FnFailed`.
fn fn_failed(name: &str, err: dyn_rt_manipulation::error::ManipulationError) -> FnKernelError {
    FnKernelError::FnFailed {
        name: name.to_string(),
        message: err.to_string(),
    }
}

/// `manipulation.get { path }` → array of all matches (empty array = no match).
fn manip_get(args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    let path = arg_str(args, "path")?;
    let doc = current_doc(ctx);
    let matches = get_str(&*doc, &path).map_err(|err| fn_failed(FN_GET, err))?;
    let values: Vec<Box<dyn Reflect>> = matches.iter().map(|m| m.reflect_clone()).collect();
    Ok(box_reflect(values))
}

/// `manipulation.set { path, value }` → number of values set. `value` is applied
/// as-is (no conversion) — a structural mismatch fails with the reflect error.
fn manip_set(args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    let path = arg_str(args, "path")?;
    let value = arg_value(args, "value")?;
    let mut doc = current_doc(ctx);
    let count = set_str(&mut *doc, &path, &*value).map_err(|err| fn_failed(FN_SET, err))?;
    ctx.set(DOC_CTX_KEY, doc);
    Ok(box_reflect(count as i64))
}

/// `manipulation.delete { path }` → number of values deleted.
fn manip_delete(args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    let path = arg_str(args, "path")?;
    let mut doc = current_doc(ctx);
    let count = delete_str(&mut *doc, &path).map_err(|err| fn_failed(FN_DELETE, err))?;
    ctx.set(DOC_CTX_KEY, doc);
    Ok(box_reflect(count as i64))
}

/// `manipulation.doc.get` → the whole current document.
fn manip_doc_get(_args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    Ok(current_doc(ctx))
}

/// `manipulation.doc.set { value }` → replace the current document (returns 1).
fn manip_doc_set(args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    let value = arg_value(args, "value")?;
    ctx.set(DOC_CTX_KEY, value);
    Ok(box_reflect(1i64))
}

/// `manipulation.doc.reset` → clear the current document (returns true when a
/// document was present).
fn manip_doc_reset(_args: &EntityMap, ctx: &FnContext) -> Result<Box<dyn Reflect>, FnKernelError> {
    let had = ctx.delete(DOC_CTX_KEY);
    Ok(box_reflect(had))
}
