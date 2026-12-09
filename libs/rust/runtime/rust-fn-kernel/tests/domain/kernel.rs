//! Data-driven suite for src/domain/kernel.rs (ADR 0004/0009): op URI consts.

use dyn_rt_rust_fn_kernel::domain::kernel::{
    ARG_TYPE_INVOCATION, ARG_TYPE_VALUE, CTX_OPS, CTX_URI_PREFIX, INVOKE_URI, KERNEL_AUTHORITY,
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
            || format!("{INVOKE_URI}|{CTX_URI_PREFIX}|{}", CTX_OPS.join(",")),
            "dynrt://rust-fn-kernel/invoke|dynrt://rust-fn-kernel/ctx/|get,set,delete,keys,reset",
            test_title = "op URI constants: invoke + ctx prefix + ops"
        ),
        case!(
            || format!("{KERNEL_AUTHORITY}|{ARG_TYPE_VALUE}|{ARG_TYPE_INVOCATION}"),
            "rust-fn-kernel|value|invocation",
            test_title = "authority + argument-type constants"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_domain_cases",
        "rust-fn-kernel domain: op URIs + arg-type consts (src/domain/kernel.rs)",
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
