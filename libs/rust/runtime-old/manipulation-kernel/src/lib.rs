//! dyn-rt-manipulation-kernel — manipulation actions **on top of the
//! fn-kernel** (ADR 0022/0024), not a kernel backend of their own.
//!
//! This module registers the `manipulation.*` functions into a shared
//! [`FnRegistry`](dyn_rt_fn_kernel::domain::kernel::FnRegistry): get / set /
//! delete at a JSONPath over a **current document** held in the fn-kernel's
//! session `FnContext` under [`DOC_CTX_KEY`](domain::DOC_CTX_KEY), plus
//! `doc.get` / `doc.set` / `doc.reset` for the document itself. A notebook
//! cell is an ordinary `dynrt://fn-kernel/invoke` directive with
//! `fn_name = "manipulation.set"` etc. — routed by the md-uri-router-kernel to
//! the fn-kernel like any other fn, so program-level walks (validate/convert
//! style loops written over a stack) are pure key-router lookups + fn invocations.
//!
//! - [`domain`] — the fn names, the ctx doc key, and the current-doc helper.
//! - [`application::register_manipulation`] — registers all `manipulation.*`
//!   fns on any registry (the dyn-rt-stack does this on its default fn
//!   registry).
//! - [`adapters::directives`] — typed cell builders (`ManipCell`) that
//!   construct/deconstruct these invoke cells without string concatenation
//!   (toml/json/yaml, feature-gated).
//!
//! ```rust
//! use std::sync::Arc;
//! use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
//! use dyn_rt_fn_kernel::domain::kernel::FnRegistry;
//! use dyn_rt_manipulation_kernel::register_manipulation;
//!
//! let registry = DefaultFnRegistry::new();
//! register_manipulation(&registry);
//! let names = registry.names();
//! assert!(names.contains(&"manipulation.get".to_string()));
//! assert!(names.contains(&"manipulation.doc.set".to_string()));
//! ```

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::register_manipulation;
pub use domain::{
    ALL_MANIPULATION_FNS, DOC_CTX_KEY, FN_DELETE, FN_DOC_GET, FN_DOC_RESET, FN_DOC_SET, FN_GET,
    FN_SET, current_doc,
};
