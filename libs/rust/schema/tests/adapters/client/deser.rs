//! Suite for `src/adapters/deser.rs` (feature `deser`): the text-format
//! adapters parse into reflected `Value`s. (Conversion of the parsed data
//! goes through the registry use cases, covered in composed.rs.)

#[path = "../../common/mod.rs"]
mod common;

use dyn_rt_reflect::Reflect;
use dyn_rt_schema::adapters::client::deser::{from_json_str, from_toml_str, from_yaml_str};
use dyn_rt_test_support::{TestReport, new_test_title};

struct DeserCase {
    test_title: Option<String>,
    run: fn() -> Result<Box<dyn Reflect>, String>,
    /// Ok(path fragment expected in the parsed structure) or Err(fragment)
    expected: Result<&'static str, &'static str>,
}

macro_rules! deser_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        DeserCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn deser_cases() {
    let test_data: Vec<_> = vec![
        deser_case!(
            || from_json_str(r#"{"a": 1, "b": "x"}"#).map_err(|e| e.to_string()),
            Ok("object"),
            test_title = "json object parses"
        ),
        deser_case!(
            || from_json_str("[1, 2, 3]").map_err(|e| e.to_string()),
            Ok("array"),
            test_title = "json array parses"
        ),
        deser_case!(
            || from_json_str("{invalid").map_err(|e| e.to_string()),
            Err("deserialization failed"),
            test_title = "malformed json errors"
        ),
        deser_case!(
            || from_yaml_str("a: 1\nb: x\n").map_err(|e| e.to_string()),
            Ok("object"),
            test_title = "yaml map parses"
        ),
        deser_case!(
            || from_toml_str("a = 1\n").map_err(|e| e.to_string()),
            Ok("object"),
            test_title = "toml table parses"
        ),
    ];

    let mut report = TestReport::new(
        "deser_cases",
        "Suite for src/adapters/deser.rs: text format parsing into reflected values.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = (case.run)();
        match (&case.expected, &got) {
            (Ok(_fragment), Ok(value)) => {
                let kind = match value.reflect_ref() {
                    dyn_rt_reflect::ReflectRef::Map(_) => "object",
                    dyn_rt_reflect::ReflectRef::Sequence(_) => "array",
                    _ => "scalar",
                };
                if kind == *_fragment {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!(
                        "expected kind {_fragment}, got {kind} ({:?})",
                        value.reflect_type_name()
                    ));
                }
            }
            (Err(fragment), Err(message)) => {
                if message.contains(fragment) {
                    report.pass(title.clone());
                } else {
                    report.fail_case(format!(
                        "expected error fragment {fragment:?}, got {message}"
                    ));
                }
            }
            _ => report.fail_case(format!(
                "expected {:?}, got {:?}",
                case.expected,
                got.map(|v| v.reflect_type_name().to_string())
            )),
        }
    }
    report.finish();
}
