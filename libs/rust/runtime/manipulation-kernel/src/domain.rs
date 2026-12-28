//! dyn-rt-manipulation-kernel domain: the fn names and the ctx key that make
//! up the "manipulation kernel" — the current document lives in the fn-kernel's
//! session context under [`DOC_CTX_KEY`], defaulting to an empty object.

use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

/// `manipulation.get { path }` — all matches at `path` in the current document,
/// returned as an array (empty = no match).
pub const FN_GET: &str = "manipulation.get";
/// `manipulation.set { path, value }` — set `value` at `path` (applied as-is, no
/// conversion); returns the number of values set.
pub const FN_SET: &str = "manipulation.set";
/// `manipulation.delete { path }` — delete all matches at `path`; returns the
/// number deleted.
pub const FN_DELETE: &str = "manipulation.delete";
/// `manipulation.doc.get` — the whole current document.
pub const FN_DOC_GET: &str = "manipulation.doc.get";
/// `manipulation.doc.set { value }` — replace the current document.
pub const FN_DOC_SET: &str = "manipulation.doc.set";
/// `manipulation.doc.reset` — clear the current document back to an empty
/// object.
pub const FN_DOC_RESET: &str = "manipulation.doc.reset";

/// Every fn [`crate::application::register_manipulation`] registers.
pub const ALL_MANIPULATION_FNS: [&str; 6] = [
    FN_GET,
    FN_SET,
    FN_DELETE,
    FN_DOC_GET,
    FN_DOC_SET,
    FN_DOC_RESET,
];

/// The [`FnContext`] key holding the current document.
pub const DOC_CTX_KEY: &str = "manipulation.doc";

/// The current document: the ctx value under [`DOC_CTX_KEY`], or an empty object
/// when unset.
pub fn current_doc(ctx: &FnContext) -> Box<dyn Reflect> {
    ctx.get(DOC_CTX_KEY)
        .unwrap_or_else(|| box_reflect(EntityMap::new()))
}
