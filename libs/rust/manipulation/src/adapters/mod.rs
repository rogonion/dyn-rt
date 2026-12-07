//! Adapters: string-path entry points. Parsing uses path's regex
//! tokenizer (the only place that crate's adapter is driven from here), then
//! delegates to the application use cases.

use dyn_rt_jsonpath::{RecursiveDescentSegments, RegexPathTokenizer, parse_path};
use dyn_rt_reflect::Reflect;
use dyn_rt_schema::SchemaRuntime;

use crate::application::{delete, for_each, get, set};
use crate::error::ManipulationError;

/// Parses `path` and gets the value(s) at it from `source`.
pub fn get_str<'a>(
    source: &'a dyn Reflect,
    path: &str,
) -> Result<Vec<&'a dyn Reflect>, ManipulationError> {
    let segments: RecursiveDescentSegments = parse_path(&RegexPathTokenizer, path);
    get(source, &segments)
}

/// Parses `path` and sets `value` at it in `source` (see [`set`]).
pub async fn set_str(
    source: &mut dyn Reflect,
    path: &str,
    value: &dyn Reflect,
    runtime: Option<&dyn SchemaRuntime>,
) -> Result<usize, ManipulationError> {
    let segments: RecursiveDescentSegments = parse_path(&RegexPathTokenizer, path);
    set(source, &segments, value, runtime).await
}

/// Parses `path` and deletes the value(s) at it from `source` (see [`delete`]).
pub fn delete_str(source: &mut dyn Reflect, path: &str) -> Result<usize, ManipulationError> {
    let segments: RecursiveDescentSegments = parse_path(&RegexPathTokenizer, path);
    delete(source, &segments)
}

/// Parses `path` and calls `callback` for each value found at it in `source`
/// (see [`for_each`]).
pub fn for_each_str(
    source: &dyn Reflect,
    path: &str,
    callback: &mut dyn FnMut(&dyn Reflect) -> bool,
) -> Result<(), ManipulationError> {
    let segments: RecursiveDescentSegments = parse_path(&RegexPathTokenizer, path);
    for_each(source, &segments, callback)
}
