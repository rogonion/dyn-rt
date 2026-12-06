//! Adapter suite for `src/adapters/built_in/scalar/primitives.rs`: the
//! primitive scalar types — kind, scalar accessors, clone, apply.

use dyn_rt_reflect::{Reflect, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct ScalarCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! scalar_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        ScalarCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn primitive_scalar_cases() {
    let test_data: Vec<_> = vec![
        scalar_case!(
            || format!("{:?}|{:?}", kind_of(&true), true.reflect_scalar_bool()),
            "Scalar|Some(true)",
            test_title = "bool: kind + scalar_bool"
        ),
        scalar_case!(
            || format!("{:?}|{:?}", kind_of(&42i64), 42i64.reflect_scalar_i64()),
            "Scalar|Some(42)",
            test_title = "i64: kind + scalar_i64"
        ),
        scalar_case!(
            || format!("{:?}|{:?}", kind_of(&2.5f64), 2.5f64.reflect_scalar_f64()),
            "Scalar|Some(2.5)",
            test_title = "f64: kind + scalar_f64"
        ),
        scalar_case!(
            || {
                let s = "hi".to_string();
                format!("{:?}|{:?}", kind_of(&s), s.reflect_scalar_string())
            },
            "Scalar|Some(\"hi\")",
            test_title = "String: kind + scalar_string"
        ),
        scalar_case!(
            || {
                let mut x = 1i64;
                let res = x.reflect_apply(&5i64);
                format!("{}|{}", res.is_ok(), x)
            },
            "true|5",
            test_title = "i64 apply copies the value"
        ),
        scalar_case!(
            || {
                let mut x = 1i64;
                let res = x.reflect_apply(&"nope".to_string());
                format!("{}|{}", res.is_err(), x)
            },
            "true|1",
            test_title = "apply from a different type is a shape mismatch"
        ),
        scalar_case!(
            || {
                let x = 7i64;
                let cloned = x.reflect_clone();
                format!("{}", cloned.reflect_scalar_i64() == Some(7))
            },
            "true",
            test_title = "scalar clone preserves the value"
        ),
        scalar_case!(
            || 3i64.reflect_stable_string(),
            "3",
            test_title = "i64 stable string"
        ),
    ];
    let mut report = TestReport::new(
        "primitive_scalar_cases",
        "Adapter suite for src/adapters/built_in/scalar/primitives.rs: primitive scalars",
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
