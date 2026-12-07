//! dyn-rt manipulation module — get/set/delete over reflected data via
//! JSONPath (port of go-json's `object` package onto dyn-rt's reflect).
//!
//! Layers per ADR 0002/0007:
//! - `domain`: the path cursor used while walking a parsed JSONPath
//! - `application`: the `get` / `set` / `delete` use cases over
//!   `&dyn Reflect` / `&mut dyn Reflect`, taking a parsed
//!   [`dyn_rt_jsonpath::RecursiveDescentSegments`], plus [`DynObject`] — the
//!   stateful entrypoint wrapper (borrowed or owned source, optional schema
//!   runtime, JSONPath accepted as text or parsed segments)
//! - `adapters`: string-path entry points (parse via path's regex
//!   tokenizer, then delegate to application)
//!
//! `set` is async and takes an optional [`dyn_rt_schema::SchemaRuntime`]: with
//! one, the converter registry is consulted at each concrete path (ADR 0014);
//! without one, schema's default TypeInfo converter coerces the value being
//! set into the destination type (a JSON array into a typed sequence field
//! appends element-wise). Missing map entries / sequence elements are created
//! from the destination type's constructor / zero value.

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::ManipulationError;
