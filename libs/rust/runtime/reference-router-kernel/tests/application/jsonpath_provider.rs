//! Data-driven suite for src/application/kernel/jsonpath_provider.rs
//! (ADR 0004/0009): the JsonPathReferenceIndex — register/keys/find, and the
//! provider grammar errors.

use dyn_rt_reference_router_kernel::application::kernel::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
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

fn reference() -> Reference {
    Reference {
        kernel: Some("rust-fn".to_string()),
        code: Some("code".to_string()),
        ..Default::default()
    }
}

#[test]
fn provider_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let (_registry, index) = sample_registry();
                format!("{:?}", index.keys())
            },
            "[\"$.refs.add\", \"$.refs.greet\", \"$.refs.libadd\"]",
            test_title = "keys() lists the registered canonical patterns, sorted"
        ),
        case!(
            || {
                let (_registry, index) = sample_registry();
                format!("db_type={}", index.db_type())
            },
            "db_type=jsonpath",
            test_title = "the provider answers to db_type jsonpath"
        ),
        case!(
            || {
                let (_registry, index) = sample_registry();
                match index.find("toml", "key = \"$.refs.add\"") {
                    Ok(Some(reference)) => format!(
                        "{}|{}",
                        reference.kernel.as_deref().unwrap_or("?"),
                        reference.code.as_deref().unwrap_or("").contains("fn_name")
                    ),
                    Ok(None) => "none".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "rust-fn|true",
            test_title = "find resolves key = \"$.refs.add\" to the registered reference"
        ),
        case!(
            || {
                let (_registry, index) = sample_registry();
                match index.find("toml", "key = \"$.refs.missing\"") {
                    Ok(None) => "none".to_string(),
                    Ok(Some(_)) => "unexpected hit".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "none",
            test_title = "find with an unmatched key returns None"
        ),
        case!(
            || {
                let (_registry, index) = sample_registry();
                index
                    .find("toml", "foo = 1")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: jsonpath lookup params lack a string key",
            test_title = "params without a string key are a parse error"
        ),
        case!(
            || {
                let (_registry, index) = sample_registry();
                index
                    .find("json", "[1, 2]")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: jsonpath lookup params are not a table",
            test_title = "non-table params (json array) are a parse error"
        ),
        case!(
            || {
                let index = JsonPathReferenceIndex::new();
                index
                    .register("not-a-path", reference())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: invalid registered pattern \"not-a-path\": invalid path: path must start at the root $: ['not-a-path']",
            test_title = "registering a non-root pattern is rejected"
        ),
        case!(
            || {
                let index = JsonPathReferenceIndex::new();
                index
                    .register("$.refs[?(@.x == 1)]", reference())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: invalid registered pattern \"$.refs[?(@.x == 1)]\": invalid path: filter selectors are not supported in $.refs['?(@.x == 1)']",
            test_title =
                "registering a filter-selector pattern is rejected (registry supports plain keys)"
        ),
        case!(
            || {
                let index = JsonPathReferenceIndex::new();
                index.register("$.refs.add", reference()).unwrap();
                index
                    .register("$.refs.add", reference())
                    .is_err()
                    .to_string()
            },
            "true",
            test_title = "re-registering the same pattern with FailIfExists errors"
        ),
    ];
    let mut report = TestReport::new(
        "provider_cases",
        "reference-router-kernel application jsonpath_provider: JsonPathReferenceIndex (src/application/kernel/jsonpath_provider.rs)",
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
