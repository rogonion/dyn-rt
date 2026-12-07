//! dyn-rt md-directives module (ADR 0018): the generic dyn-rt markdown-directive
//! machinery shared by the runtime kernels (md-router-kernel, rust-fn-kernel,
//! reference-router-kernel, …). A code cell is markdown; a fenced block whose
//! info string carries a URI-like `dynrt.<domain>[/path][?query]` tag (spaced or
//! url-like `?dynrt=`) is a directive. The code-block type token is REQUIRED and
//! free-form (toml/json/yaml usual, not locked) — it is the directive's backing
//! language/format and a search dimension.
//!
//! - `domain` — [`DirectiveKey`] / [`Directive`] / [`DirectiveQuery`] / `parse_code_info`.
//! - `application` — comrak `PostProcessor` extraction + the stateful
//!   [`DirectiveManager`] (iterator + structured search; HOFs filter/map/reduce/
//!   find/count/first/next come from `Iterator`).
//! - `adapters::directive_serde` — serde (de)serialization of payloads into typed
//!   shapes (`DirectiveExt::cast::<T>()`, `Directive::from_typed`, `DirectiveCell`
//!   builder). Each kernel defines its OWN directive shape; this crate only
//!   provides the machinery.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::MdDirectivesError;
