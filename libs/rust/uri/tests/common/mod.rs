//! Shared helpers for the dyn-rt-uri test suites (ADR 0009): the shared
//! conformance table loader (ADR 0004 tier 2 — `libs/testdata/` is shared with
//! the TypeScript port).

use serde_json::Value;

/// Reads the shared conformance table `libs/testdata/uri/cases.json`.
pub fn conformance_cases() -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/uri/cases.json");
    let doc: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("cases.json")).expect("json");
    doc["cases"].as_array().expect("cases array").clone()
}
