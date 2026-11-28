//! Suite for `src/application/convert.rs`: the default TypeInfo-based
//! converter (`convert_by_type_info`), the fallback used when no converter
//! registry entry matches a path.

#[path = "../common/mod.rs"]
mod common;

use dyn_rt_reflect::{Reflect, TypeInfo, box_reflect};
use dyn_rt_schema::application::convert_by_type_info;
use dyn_rt_shared::Value;
use dyn_rt_test_support::{TestReport, new_test_title};

struct ConvertCase {
    test_title: Option<String>,
    source: Box<dyn Reflect>,
    target: &'static TypeInfo,
    /// Ok(description of the produced value) or Err(message fragment)
    expected: Result<String, &'static str>,
}

macro_rules! convert_case {
    ($source:expr, $target:expr, $expected:expr $(, test_title = $title:expr)?) => {
        ConvertCase {
            test_title: None $(.or(Some($title.to_string())))?,
            source: $source,
            target: $target,
            expected: $expected,
        }
    };
}

fn describe(value: &dyn Reflect) -> String {
    if let Some(i) = value.reflect_scalar_i64() {
        return format!("i64:{i}");
    }
    if let Some(f) = value.reflect_scalar_f64() {
        return format!("f64:{f}");
    }
    if let Some(b) = value.reflect_scalar_bool() {
        return format!("bool:{b}");
    }
    if let Some(s) = value.reflect_scalar_string() {
        return format!("string:{s}");
    }
    format!("other:{}", value.reflect_type_name())
}

#[test]
fn convert_by_type_info_cases() {
    let test_data: Vec<_> = vec![
        convert_case!(
            box_reflect("42".to_string()),
            dyn_rt_reflect::type_info::<i64>(),
            Ok("i64:42".to_string()),
            test_title = "string parses into i64"
        ),
        convert_case!(
            box_reflect(7_i64),
            dyn_rt_reflect::type_info::<f64>(),
            Ok("f64:7".to_string()),
            test_title = "i64 widens into f64"
        ),
        convert_case!(
            box_reflect(true),
            dyn_rt_reflect::type_info::<String>(),
            Ok("string:true".to_string()),
            test_title = "bool renders into String"
        ),
        convert_case!(
            box_reflect(5_i64),
            dyn_rt_reflect::type_info::<i64>(),
            Ok("i64:5".to_string()),
            test_title = "same concrete type clones as-is"
        ),
        convert_case!(
            box_reflect(Value::from(9_i64)),
            dyn_rt_reflect::type_info::<i64>(),
            Ok("i64:9".to_string()),
            test_title = "shared Value number unwraps into i64"
        ),
        convert_case!(
            box_reflect("not-a-number".to_string()),
            dyn_rt_reflect::type_info::<i64>(),
            Err("conversion failed"),
            test_title = "unparseable string fails conversion"
        ),
    ];

    let mut report = TestReport::new(
        "convert_by_type_info_cases",
        "Suite for src/application/convert.rs: convert_by_type_info.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = convert_by_type_info(case.source.as_ref(), case.target);
        match (&case.expected, &got) {
            (Ok(expected), Ok(value)) => {
                let got_desc = describe(value.as_ref());
                if &got_desc != expected {
                    report.fail_case(format!("expected {expected}, got {got_desc}"));
                } else {
                    report.pass(title.clone());
                }
            }
            (Err(fragment), Err(err)) => {
                if err.to_string().contains(fragment) {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!("expected error fragment {fragment:?}, got {err}"));
                }
            }
            _ => report.fail_case(format!(
                "expected {:?}, got {:?}",
                case.expected,
                got.map(|v| describe(v.as_ref()))
            )),
        }
    }
    report.finish();
}
