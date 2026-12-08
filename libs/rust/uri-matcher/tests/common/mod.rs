//! Shared helpers for the dyn-rt-uri-matcher test suites (ADR 0009): the shared
//! conformance table loader (ADR 0004 tier 2 — `libs/testdata/` is shared with
//! the TypeScript port) plus the error-variant name mapper used to compare
//! against the table's `error` field.

use serde_json::Value;

/// Reads the shared conformance table `libs/testdata/uri-matcher/patterns.json`.
pub fn pattern_cases() -> Vec<Value> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/uri-matcher/patterns.json"
    );
    let doc: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("patterns.json")).expect("json");
    doc["cases"].as_array().expect("cases array").clone()
}

/// Maps a [`UriPatternError`] to its variant name for table comparison.
// used by tests/domain.rs only; the application target includes this module too
#[allow(dead_code)]
pub fn error_kind(err: &dyn_rt_uri_matcher::UriPatternError) -> &'static str {
    use dyn_rt_uri_matcher::UriPatternError::*;
    match err {
        InvalidScheme { .. } => "InvalidScheme",
        InvalidChunk { .. } => "InvalidChunk",
        InvalidSegment { .. } => "InvalidSegment",
        InvalidQueryOrFragment { .. } => "InvalidQueryOrFragment",
        Adapter(_) => "Adapter",
        _ => "other",
    }
}
