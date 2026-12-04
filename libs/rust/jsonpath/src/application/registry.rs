//! The registry registration use case: parse + canonicalize + set into any
//! [`PathRegistry`] port implementation.

use super::parse::parse_path;
use crate::domain::{PathPattern, PathRegistry, PathRegistryError, PathTokenizer, SetMode};

/// Parse `path` with `tokenizer` and register the canonical pattern under
/// `name` in `registry` (see [`PathRegistry::set`] for the mode semantics).
/// Parse/validity errors surface here, at registration time.
pub fn register_path<V>(
    tokenizer: &dyn PathTokenizer,
    registry: &mut dyn PathRegistry<V>,
    name: &str,
    path: &str,
    value: V,
    mode: SetMode,
) -> Result<(), PathRegistryError> {
    let pattern = PathPattern::new(parse_path(tokenizer, path))?;
    registry.set(name, pattern, value, mode)
}
