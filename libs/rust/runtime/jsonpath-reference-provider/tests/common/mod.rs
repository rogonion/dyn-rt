//! Shared helpers for the jsonpath-reference-provider test suites (ADR 0009).

// Reflect values are not Send/Sync, so Arc'd indexes are not either — fine for tests.
#![allow(clippy::arc_with_non_send_sync)]
#![allow(dead_code)]

use dyn_rt_jsonpath_reference_provider::adapters::jsonpath_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::domain::kernel::Reference;

/// A sample index with three registered references.
pub fn sample_index() -> JsonPathReferenceIndex {
    let index = JsonPathReferenceIndex::new();
    index
        .register(
            "$.refs.add",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("fn_name = \"add\"".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
        .register(
            "$.refs.greet",
            Reference {
                kernel: Some("rust-fn".to_string()),
                code: Some("fn_name = \"greet\"".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
        .register(
            "$.refs.libadd",
            Reference {
                kernel: Some("rust-fn".to_string()),
                notebook: Some("lib.ipynb".to_string()),
                cell_id: Some("cell-invoke-add".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    index
}

/// A full cell markdown carrying the provider's own tag with the given key.
pub fn cell_with_key(key: &str) -> String {
    format!(
        "```toml dynrt.md-router-kernel.config\nname = \"reference-router\"\n```\n\n```toml dynrt.reference-router-kernel.lookup\nreference_db_type = \"jsonpath\"\n```\n\n```toml dynrt.jsonpath-reference-provider.lookup\nkey = \"{key}\"\n```\n"
    )
}
