//! Data-driven suite for src/domain/kernel.rs (ADR 0004/0009): the op URI
//! consts and the ResolvedDirective model (new + info).

use dyn_rt_jsonpath_router_kernel::domain::kernel::{
    KERNEL_AUTHORITY, LOOKUP_URI, ResolvedDirective,
};
use dyn_rt_test_support::{TestReport, new_test_title};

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
fn domain_kernel_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || format!("{KERNEL_AUTHORITY}|{LOOKUP_URI}"),
            "jsonpath-router-kernel|dynrt://jsonpath-router-kernel/lookup",
            test_title = "op URI consts: authority + lookup op"
        ),
        case!(
            || {
                let d = ResolvedDirective::new(
                    "toml",
                    "dynrt://rust-fn-kernel/invoke",
                    "fn_name = \"add\"\n",
                );
                format!("{}|{}|{}|{}", d.format, d.uri, d.info(), d.body)
            },
            "toml|dynrt://rust-fn-kernel/invoke|toml dynrt://rust-fn-kernel/invoke|fn_name = \"add\"\n",
            test_title = "ResolvedDirective::new keeps parts; info() is the fence info string '<format> <uri>'"
        ),
        case!(
            || {
                let a = ResolvedDirective::new("toml", "dynrt://x/y", "b");
                let b = a.clone();
                format!(
                    "{}|{}",
                    a == b,
                    ResolvedDirective::new("toml", "dynrt://x/z", "b") == a
                )
            },
            "true|false",
            test_title = "ResolvedDirective: Clone + PartialEq by value"
        ),
    ];
    let mut report = TestReport::new(
        "jsonpath_router_domain_kernel_cases",
        "jsonpath-router-kernel domain: op URIs + ResolvedDirective (src/domain/kernel.rs)",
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
