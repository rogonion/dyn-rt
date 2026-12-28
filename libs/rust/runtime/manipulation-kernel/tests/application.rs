//! Data-driven suite for src/application.rs (ADR 0004/0009):
//! register_manipulation — every manipulation.* fn over the shared
//! .ipynb fixtures (libs/testdata/manipulation-kernel/), executed through
//! DefaultFnKernel. Each fixture cell is self-contained (doc.set first).

// Reflect values are not Send/Sync — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

#[path = "common/mod.rs"]
mod common;

use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{code_cell_of, run_cell};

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

#[tokio::test]
async fn register_manipulation_fixture_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async { { run_cell(&code_cell_of("doc-set-get.ipynb").1).await } },
            "ok|1,{a:1,b:{c:2}}|",
            test_title = "doc-set-get.ipynb: doc.set then doc.get round-trips the document"
        ),
        case!(
            async { { run_cell(&code_cell_of("get-paths.ipynb").1).await } },
            "ok|1,[a|b]|",
            test_title = "get-paths.ipynb: get $.store.book[*].title returns all matches"
        ),
        case!(
            async { { run_cell(&code_cell_of("get-missing.ipynb").1).await } },
            "ok|1,[]|",
            test_title = "get-missing.ipynb: get at a missing path returns an empty array"
        ),
        case!(
            async { { run_cell(&code_cell_of("set-create.ipynb").1).await } },
            "ok|1,1,{a:1,b:5}|",
            test_title = "set-create.ipynb: set creates the missing $.b.c key, count 1"
        ),
        case!(
            async { { run_cell(&code_cell_of("set-invocation.ipynb").1).await } },
            "ok|1,1,{a:1,b:42}|",
            test_title = "set-invocation.ipynb: set with an invocation value (answer -> 42) sets the native value"
        ),
        case!(
            async { { run_cell(&code_cell_of("delete.ipynb").1).await } },
            "ok|1,1,{b:2}|",
            test_title = "delete.ipynb: delete $.a removes the key, count 1"
        ),
        case!(
            async { { run_cell(&code_cell_of("doc-reset.ipynb").1).await } },
            "ok|1,true,{}|",
            test_title = "doc-reset.ipynb: doc.reset clears the document back to {}"
        ),
        case!(
            async { { run_cell(&code_cell_of("set-type-mismatch.ipynb").1).await } },
            "error|1|fn 'manipulation.set' failed: apply failed: shape mismatch in 'reflect_apply': target 'i64', source 'dyn_rt_notebook_runtime::EntityMap'",
            test_title = "set-type-mismatch.ipynb: setting a map onto a number fails (ReflectApply, no conversion)"
        ),
        case!(
            async { { run_cell(&code_cell_of("get-json.ipynb").1).await } },
            "ok|1,[2]|",
            test_title = "get-json.ipynb: json-format directives work the same (get $.a[1] -> 2)"
        ),
        case!(
            async { { run_cell(&code_cell_of("set-missing-key.ipynb").1).await } },
            "error|1|fn 'manipulation.set' failed: value at path segment invalid: cannot create missing map entry: no default for the value type",
            test_title = "set-missing-key.ipynb: setting a missing EntityMap key fails (no default for the value type) — set existing keys or typed maps"
        ),
    ];
    let mut report = TestReport::new(
        "register_manipulation_fixture_cases",
        "manipulation-kernel application: register_manipulation fns over shared .ipynb fixtures (src/application.rs)",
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
