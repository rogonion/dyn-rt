//! dyn-rt manipulation module — get/set/delete over reflected data via
//! JSONPath (port of go-json's `object` package onto dyn-rt's reflect).
//!
//! Layers per ADR 0002/0007:
//! - `domain`: the path cursor used while walking a parsed JSONPath
//! - `application`: the `get` / `set` / `delete` use cases over
//!   `&dyn Reflect` / `&mut dyn Reflect`, taking a parsed
//!   [`dyn_rt_jsonpath::RecursiveDescentSegments`], plus [`DynObject`] — the
//!   stateful entrypoint wrapper (borrowed or owned source, JSONPath accepted
//!   as text or parsed segments)
//! - `adapters`: string-path entry points (parse via path's regex
//!   tokenizer, then delegate to application)
//!
//! `set` coerces the value being set into the destination type with the
//! default TypeInfo converter ([`convert_by_type_info`]; a JSON array into a
//! typed sequence field appends element-wise). Missing map entries / sequence
//! elements are created from the destination type's constructor / zero value.
//! (On `main` an optional schema runtime could guide coercion per path; on
//! this branch manipulation has no schema dependency — registry-guided
//! conversion is schema's job and will wrap `set` with pre-converted values.)

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::ManipulationError;
