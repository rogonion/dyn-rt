//! Data-driven suite for src/adapters/directives.rs (ADR 0004/0009): typed
//! ManipCell builders — round-trip (payload -> directive -> payload) and
//! equivalence (a typed-built cell produces the SAME outcome as the shared
//! .ipynb fixture cell).

use dyn_rt_fn_kernel::adapters::directives::InvokePayload;
use dyn_rt_manipulation_kernel::adapters::directives::{ManipCell, manip_payload_of};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::run_cell;

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

/// Runs the cell built by `build` and summarizes like the fixture runner.
async fn run_built(
    build: fn() -> Result<ManipCell, dyn_rt_fn_kernel::error::FnKernelError>,
) -> String {
    let cell = build().expect("build");
    run_cell(&cell.to_markdown()).await
}

#[tokio::test]
async fn directives_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    // round-trip: ManipCell -> markdown -> directives -> payloads
                    let cell = ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1}), "toml")
                        .unwrap()
                        .get("$.a", "toml")
                        .unwrap();
                    let md = cell.to_markdown();
                    let directives = cell.as_slice();
                    let mut names = Vec::new();
                    for d in directives {
                        let (name, _payload) = manip_payload_of(d).expect("manip payload");
                        names.push(name);
                    }
                    // and the payload parses back to the same shape
                    let payload = InvokePayload::from_directive(&directives[1]).unwrap();
                    format!(
                        "{}|{}|{}",
                        names.join(","),
                        payload.fn_name,
                        md.contains("dynrt://fn-kernel/invoke")
                    )
                }
            },
            "manipulation.doc.set,manipulation.get|manipulation.get|true",
            test_title =
                "round-trip: doc_set + get build markdown with invoke directives and parse back"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1, "b": {"c": 2}}), "toml")
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,{a:1,b:{c:2}}|",
            test_title = "equivalence: typed doc_set+doc_get cell == doc-set-get.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                    .doc_set(
                        &serde_json::json!({"store": {"book": [{"title": "a"}, {"title": "b"}]}}),
                        "toml",
                    )
                    .and_then(|c| c.get("$.store.book[*].title", "toml"))
                })
                .await
            },
            "ok|1,[a|b]|",
            test_title = "equivalence: typed doc_set+get cell == get-paths.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1, "b": 0}), "toml")
                        .and_then(|c| c.set("$.b", &5i64, "toml"))
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,1,{a:1,b:5}|",
            test_title = "equivalence: typed doc_set+set+doc_get cell == set-create.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1, "b": 0}), "toml")
                        .and_then(|c| {
                            c.set_invocation(
                                "$.b",
                                "answer",
                                std::collections::BTreeMap::new(),
                                "toml",
                            )
                        })
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,1,{a:1,b:42}|",
            test_title = "equivalence: typed set_invocation cell == set-invocation.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1, "b": 2}), "toml")
                        .and_then(|c| c.delete("$.a", "toml"))
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,1,{b:2}|",
            test_title = "equivalence: typed delete cell == delete.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": [1, 2]}), "json")
                        .and_then(|c| c.get("$.a[1]", "json"))
                })
                .await
            },
            "ok|1,[2]|",
            test_title = "equivalence: typed json-format cell == get-json.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set(&serde_json::json!({"a": 1}), "toml")
                        .and_then(|c| c.doc_reset("toml"))
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,true,{}|",
            test_title = "equivalence: typed doc_reset cell == doc-reset.ipynb outcome"
        ),
        case!(
            async {
                run_built(|| {
                    ManipCell::new()
                        .doc_set_invocation("answer", std::collections::BTreeMap::new(), "toml")
                        .and_then(|c| c.doc_get("toml"))
                })
                .await
            },
            "ok|1,42|",
            test_title = "doc_set_invocation: doc.set with value=invocation(answer) sets the native 42, doc.get returns it"
        ),
    ];
    let mut report = TestReport::new(
        "directives_cases",
        "manipulation-kernel adapters/directives: typed ManipCell builders, round-trips + fixture equivalence (src/adapters/directives.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
