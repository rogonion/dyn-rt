//! JSON codec for the URI tree (feature `serde-json`): the serde_json crate is
//! imported only here (ADR 0002/0003); the tree types derive serde behind the
//! `serde` feature.

use crate::domain::UriReference;
use crate::error::UriError;

/// Serializes the tree as a JSON string.
pub fn to_json(reference: &UriReference) -> Result<String, UriError> {
    serde_json::to_string_pretty(reference).map_err(|err| UriError::Adapter(Box::new(err)))
}

/// Parses a JSON string back into the tree.
pub fn from_json(json: &str) -> Result<UriReference, UriError> {
    serde_json::from_str(json).map_err(|err| UriError::Adapter(Box::new(err)))
}
