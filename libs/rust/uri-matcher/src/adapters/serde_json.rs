//! JSON codec for URI pattern trees (feature `serde-json`): the serde_json
//! crate is imported only here (ADR 0002/0003); the pattern types derive serde
//! behind the `serde` feature.

use crate::domain::UriPattern;
use crate::error::UriPatternError;

/// Serializes a pattern tree as a JSON string.
pub fn to_json(pattern: &UriPattern) -> Result<String, UriPatternError> {
    serde_json::to_string_pretty(pattern).map_err(|err| UriPatternError::Adapter(Box::new(err)))
}

/// Parses a JSON string back into a pattern tree.
pub fn from_json(json: &str) -> Result<UriPattern, UriPatternError> {
    serde_json::from_str(json).map_err(|err| UriPatternError::Adapter(Box::new(err)))
}
