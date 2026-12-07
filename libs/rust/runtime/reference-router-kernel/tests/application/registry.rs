//! Data-driven suite for src/application/kernel/registry.rs (ADR 0004/0009):
//! the standalone ReferenceRegistry — register/provider/db_types/resolve, and
//! the UnknownDbType error listing the registered types.

use dyn_rt_reference_router_kernel::application::kernel::ReferenceRegistry;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::sample_registry;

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
                let registry = ReferenceRegistry::new();
                format!("{:?}", registry.db_types())
            },
            "[]",
            test_title = "a fresh registry has no db types"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                format!(
                    "{:?}|{}|{}",
                    registry.db_types(),
                    registry.provider("jsonpath").is_some(),
                    registry.provider("sparql").is_some()
                )
            },
            "[\"jsonpath\"]|true|false",
            test_title = "register_provider exposes the provider under its db_type"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                registry
                    .resolve("sparql", "toml", "query = \"x\"")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown reference_db_type 'sparql' (registered: [\"jsonpath\"])",
            test_title = "resolve on an unregistered db type: UnknownDbType with the known types"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                match registry.resolve("jsonpath", "toml", "key = \"$.refs.add\"") {
                    Ok(Some(reference)) => format!(
                        "{}|{}",
                        reference.kernel.as_deref().unwrap_or("?"),
                        reference.code.is_some()
                    ),
                    Ok(None) => "none".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "rust-fn|true",
            test_title = "resolve jsonpath $.refs.add returns the registered reference"
        ),
        case!(
            || {
                let (registry, _index) = sample_registry();
                match registry.resolve("jsonpath", "toml", "key = \"$.refs.missing\"") {
                    Ok(None) => "none".to_string(),
                    Ok(Some(_)) => "unexpected hit".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "none",
            test_title = "resolve with an unmatched key is Ok(None) — the kernel turns it into UnknownReference"
        ),
    ];
    let mut report = TestReport::new(
        "registry_cases",
        "reference-router-kernel application registry: ReferenceRegistry (src/application/kernel/registry.rs)",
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
