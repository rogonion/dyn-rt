//! Data-driven suite for src/adapters/jsonpath_provider.rs (ADR 0004/0009):
//! the JsonPathReferenceIndex as a ReferenceProvider — register/keys, and
//! `find` over ENTIRE raw cell markdowns (the provider recognizes its own
//! `dynrt.jsonpath-reference-provider.lookup` tag; the router's snippets are
//! just other content to it).

use dyn_rt_jsonpath_reference_provider::adapters::jsonpath_provider::JsonPathReferenceIndex;
use dyn_rt_reference_router_kernel::domain::kernel::{Reference, ReferenceProvider};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{cell_with_key, sample_index};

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
            || format!("{:?}", sample_index().keys()),
            "[\"$.refs.add\", \"$.refs.greet\", \"$.refs.libadd\"]",
            test_title = "keys() lists the registered canonical patterns, sorted"
        ),
        case!(
            || format!("db_type={}", sample_index().db_type()),
            "db_type=jsonpath",
            test_title = "the provider answers to db_type jsonpath"
        ),
        case!(
            || {
                let index = sample_index();
                match index.find(&cell_with_key("$.refs.add")) {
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
            test_title = "find over the FULL cell markdown resolves key = \"$.refs.add\" (router snippets ignored)"
        ),
        case!(
            || {
                let index = sample_index();
                match index.find(&cell_with_key("$.refs.missing")) {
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
                let index = sample_index();
                index
                    .find("no provider tag here, just prose\n")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: no dynrt.jsonpath-reference-provider.lookup snippet in cell",
            test_title = "raw code without the provider's own tag: the PROVIDER reports it"
        ),
        case!(
            || {
                let index = sample_index();
                let code = "```toml dynrt.jsonpath-reference-provider.lookup\nfoo = 1\n```\n";
                index
                    .find(code)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: jsonpath lookup params lack a string key",
            test_title = "own tag present but no string key: parse error"
        ),
        case!(
            || {
                let index = sample_index();
                let code = "```json dynrt.jsonpath-reference-provider.lookup\n[1, 2]\n```\n";
                index
                    .find(code)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "lookup parse error: jsonpath lookup params are not a table",
            test_title = "non-table params (json array fence) are a parse error"
        ),
        case!(
            || {
                let index = sample_index();
                // url-like info-string tag form + yaml format
                let code = "```yaml?dynrt=jsonpath-reference-provider.lookup\nkey: \"$.refs.greet\"\n```\n";
                match index.find(code) {
                    Ok(Some(reference)) => reference.code.unwrap_or_default(),
                    Ok(None) => "none".to_string(),
                    Err(err) => format!("err:{err}"),
                }
            },
            "fn_name = \"greet\"",
            test_title = "url-like tag (```yaml?dynrt=...) and yaml format work too"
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
        "jsonpath-reference-provider adapters jsonpath_provider: JsonPathReferenceIndex (src/adapters/jsonpath_provider.rs)",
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
