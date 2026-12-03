//! Suite for `src/application/validate.rs`: the default TypeInfo-based
//! validator (`validate_by_type_info`), the fallback used when no validator
//! registry entry matches a path.

#[path = "../../common/mod.rs"]
mod common;

use dyn_rt_reflect::{Reflect, box_reflect};
use dyn_rt_schema::application::validate_by_type_info;
use dyn_rt_test_support::{TestReport, new_test_title};

struct ValidateCase {
    test_title: Option<String>,
    data: Box<dyn Reflect>,
    target: &'static dyn_rt_reflect::TypeInfo,
    path: &'static str,
    expect_valid: bool,
}

macro_rules! validate_case {
    ($data:expr, $target:expr, $path:expr, $valid:expr $(, test_title = $title:expr)?) => {
        ValidateCase {
            test_title: None $(.or(Some($title.to_string())))?,
            data: $data,
            target: $target,
            path: $path,
            expect_valid: $valid,
        }
    };
}

#[test]
fn validate_by_type_info_cases() {
    let test_data: Vec<_> = vec![
        validate_case!(
            box_reflect(42_i64),
            dyn_rt_reflect::type_info::<i64>(),
            "$.a",
            true,
            test_title = "same concrete type validates"
        ),
        validate_case!(
            box_reflect("42".to_string()),
            dyn_rt_reflect::type_info::<i64>(),
            "$.a",
            true,
            test_title = "coercible scalar validates against scalar target"
        ),
        validate_case!(
            box_reflect(dyn_rt_reflect::entity_map! { "a" => box_reflect(1_i64) }),
            dyn_rt_reflect::type_info::<i64>(),
            "$.a",
            false,
            test_title = "a map does not validate against a scalar target"
        ),
        validate_case!(
            box_reflect(1_i64),
            dyn_rt_reflect::type_info::<Vec<i64>>(),
            "$.a",
            false,
            test_title = "a scalar does not validate against a non-scalar target"
        ),
    ];

    let mut report = TestReport::new(
        "validate_by_type_info_cases",
        "Suite for src/application/validate.rs: validate_by_type_info.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = validate_by_type_info(&*case.data, case.target, case.path);
        let got_valid = got.is_ok();
        if got_valid != case.expect_valid {
            report.fail_case(format!(
                "expected valid={}, got {:?}",
                case.expect_valid, got
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}
