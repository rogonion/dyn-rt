//! dyn-rt md-directive module (ADR 0018/0019, rewritten): the generic
//! markdown-directive machinery, scheme-agnostic. A code cell is markdown; a
//! fenced block whose info string is `<format> <absolute-URI>` (spaced) or
//! `<format>?<absolute-URI>` (url-like) is a **directive**:
//!
//! - the URI (parsed by `dyn-rt-uri`, RFC 3986) is the request line — scheme +
//!   authority + path address the target, `?query` carries params; any scheme
//!   works, this crate declares none of its own;
//! - the format token (code-block type) is the body's content type and is
//!   REQUIRED — that is what marks the fence as a directive rather than plain
//!   code;
//! - the fenced literal is the optional body (`None` = pure-URI directive).
//!
//! - `domain` — [`Directive`], `parse_code_info`, [`DirectiveQuery`].
//! - `application` — comrak `PostProcessor` extraction and the Iterator-first
//!   [`Directives`] collection: `iter()`/`search()`/`by_*` all return the lazy
//!   [`DirectiveIter`] (HOFs `filter`/`map`/`reduce`/`find`/`count`/`next`/…
//!   come from `Iterator`).
//! - `adapters::directive_serde` — serde (de)serialization of bodies into typed
//!   shapes (`DirectiveExt::cast::<T>()`, `Directive::from_typed`,
//!   `Directive::pure`, `DirectiveCell` builder). Each consumer defines its OWN
//!   directive shape; this crate only provides the machinery.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

// re-exported so consumers construct directive URIs (Uri::builder()) from one place
pub use dyn_rt_uri;

pub use application::*;
pub use domain::*;
pub use error::MdDirectiveError;
