//! Data-driven suite for src/application/kernel/registry.rs (ADR 0004/0009):
//! LookupRegistry register/remove/names/len + resolve via jsonpath lineage
//! matching (exact key, deeper key under a registered parent pattern, miss).

use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::registry_with_ref;

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let registry = registry_with_ref();
                format!(
                    "{}|{}|{}",
                    registry.len(),
                    registry.is_empty(),
                    registry.names().join(",")
                )
            },
            "1|false|add-ref",
            test_title = "register one pattern: len/names/is_empty"
        ),
        case!(
            || {
                let registry = registry_with_ref();
                let resolved = registry.resolve("$.refs.add").unwrap();
                match resolved {
                    Some(d) => format!("{}|{}", d.uri, d.info()),
                    None => "none".to_string(),
                }
            },
            "dynrt://rust-fn-kernel/invoke|toml dynrt://rust-fn-kernel/invoke",
            test_title = "resolve('$.refs.add') -> the registered ResolvedDirective"
        ),
        case!(
            || {
                let registry = registry_with_ref();
                let miss = registry.resolve("$.refs.nope").unwrap();
                format!("{}", miss.is_none())
            },
            "true",
            test_title =
                "resolve of an unregistered key -> Ok(None) (kernel maps it to UnknownReference)"
        ),
        case!(
            || {
                let registry = registry_with_ref();
                registry
                    .register(
                        "wild",
                        "$.refs.*",
                        ResolvedDirective::new(
                            "toml",
                            "dynrt://rust-fn-kernel/invoke",
                            "fn_name = \"double\"\n",
                        ),
                    )
                    .unwrap();
                let hit = registry.resolve("$.refs.double").unwrap();
                let best = registry.resolve("$.refs.add").unwrap();
                format!(
                    "{}|{}",
                    hit.map(|d| d.body).unwrap_or_default(),
                    best.map(|d| d.uri).unwrap_or_default()
                )
            },
            "fn_name = \"double\"\n|dynrt://rust-fn-kernel/invoke",
            test_title = "wildcard pattern '$.refs.*' matches '$.refs.double'; exact pattern still wins for '$.refs.add' (score order)"
        ),
        case!(
            || {
                let registry = registry_with_ref();
                let dup = registry.register(
                    "add-ref",
                    "$.refs.add",
                    ResolvedDirective::new("toml", "dynrt://x/y", ""),
                );
                format!("{}|{}", dup.is_err(), registry.len())
            },
            "true|1",
            test_title = "FailIfExists: re-registering the same name errors, registry unchanged"
        ),
        case!(
            || {
                let registry = registry_with_ref();
                let removed = registry.remove("add-ref");
                let again = registry.remove("add-ref");
                format!("{}|{}|{}", removed, again, registry.is_empty())
            },
            "true|false|true",
            test_title = "remove: first call true, second false, registry empty"
        ),
        case!(
            || {
                // clones share the same store (Arc<Mutex<..>>)
                let registry = registry_with_ref();
                let shared = registry.clone();
                shared
                    .register(
                        "extra",
                        "$.x",
                        ResolvedDirective::new("json", "dynrt://x/y", "{}"),
                    )
                    .unwrap();
                format!("{}|{}", registry.len(), registry.names().join(","))
            },
            "2|add-ref,extra",
            test_title =
                "LookupRegistry::clone shares the store (provisioner hands clones to every kernel)"
        ),
    ];
    let mut report = TestReport::new(
        "jsonpath_router_registry_cases",
        "jsonpath-router-kernel application: LookupRegistry over JsonPathRegistry (src/application/kernel/registry.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
