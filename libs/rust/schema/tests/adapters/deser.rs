//! Suite for `src/adapters/deser.rs` (feature `deser`): the text-format
//! adapters parse into reflected value trees. (Conversion of the parsed data
//! goes through the registry use cases, covered in dynrt_runtime.rs.)

#[path = "../common/mod.rs"]
mod common;

use dyn_rt_reflect::{Reflect, as_map, box_reflect};
use dyn_rt_schema::adapters::deser::{from_json_str, from_toml_str, from_yaml_str};
use dyn_rt_test_support::{TestReport, new_test_title};

/// Which value tree the parsed result must downcast to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum TreeKind {
    Json,
    Yaml,
    Toml,
}

impl TreeKind {
    fn matches(&self, value: &dyn Reflect) -> bool {
        let any = value.reflect_as_any();
        match self {
            TreeKind::Json => any.downcast_ref::<serde_json::Value>().is_some(),
            TreeKind::Yaml => any.downcast_ref::<serde_yaml::Value>().is_some(),
            TreeKind::Toml => any.downcast_ref::<toml::Value>().is_some(),
        }
    }
}

struct DeserCase {
    test_title: Option<String>,
    run: fn() -> Result<Box<dyn Reflect>, String>,
    /// Ok(type name expected from reflect_type_name) or Err(fragment in the error)
    expected: Result<&'static str, &'static str>,
    /// when Some, the parsed value must downcast to that tree
    tree: Option<TreeKind>,
}

macro_rules! deser_case {
    ($run:expr, $expected:expr $(, tree = $tree:expr)? $(, test_title = $title:expr)?) => {
        DeserCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
            tree: None $(.or(Some($tree)))?,
        }
    };
}

#[test]
fn deser_cases() {
    let test_data: Vec<_> = vec![
        deser_case!(
            || from_json_str(r#"{"a": 1, "b": "x"}"#).map_err(|e| e.to_string()),
            Ok("object"),
            tree = TreeKind::Json,
            test_title = "json object parses (json tree)"
        ),
        deser_case!(
            || from_json_str("[1, 2, 3]").map_err(|e| e.to_string()),
            Ok("array"),
            tree = TreeKind::Json,
            test_title = "json array parses"
        ),
        deser_case!(
            || from_json_str("{invalid").map_err(|e| e.to_string()),
            Err("deserialization failed"),
            test_title = "malformed json errors"
        ),
        deser_case!(
            || from_yaml_str("a: 1\nb: x\n", false).map_err(|e| e.to_string()),
            Ok("object"),
            tree = TreeKind::Json,
            test_title = "yaml map normalized into the json tree"
        ),
        deser_case!(
            || from_yaml_str("a: 1\nb: x\n", true).map_err(|e| e.to_string()),
            Ok("object"),
            tree = TreeKind::Yaml,
            test_title = "yaml map native keeps the yaml tree"
        ),
        deser_case!(
            || from_yaml_str("- 1\n- 2\n", true).map_err(|e| e.to_string()),
            Ok("array"),
            tree = TreeKind::Yaml,
            test_title = "yaml sequence native parses"
        ),
        deser_case!(
            || from_yaml_str("a: [", true).map_err(|e| e.to_string()),
            Err("deserialization failed"),
            test_title = "malformed native yaml errors"
        ),
        deser_case!(
            || from_toml_str("a = 1\n", false).map_err(|e| e.to_string()),
            Ok("object"),
            tree = TreeKind::Json,
            test_title = "toml table normalized into the json tree"
        ),
        deser_case!(
            || from_toml_str("a = 1\n", true).map_err(|e| e.to_string()),
            Ok("table"),
            tree = TreeKind::Toml,
            test_title = "toml table native keeps the toml tree"
        ),
        deser_case!(
            || {
                let parsed = from_toml_str("d = 1979-05-27\n", true).map_err(|e| e.to_string())?;
                let cell = as_map(parsed.as_ref())
                    .and_then(|map| map.reflect_get(&box_reflect("d".to_string())))
                    .ok_or_else(|| "missing key d".to_string())?;
                Ok(cell.reflect_clone())
            },
            Ok("datetime"),
            test_title = "toml datetime stays a datetime in the native tree"
        ),
        deser_case!(
            || {
                let parsed = from_toml_str("d = 1979-05-27\n", false).map_err(|e| e.to_string())?;
                let cell = as_map(parsed.as_ref())
                    .and_then(|map| map.reflect_get(&box_reflect("d".to_string())))
                    .ok_or_else(|| "missing key d".to_string())?;
                Ok(cell.reflect_clone())
            },
            Ok("object"),
            test_title =
                "toml datetime becomes toml's opaque marker map in the normalized json tree"
        ),
    ];

    let mut report = TestReport::new(
        "deser_cases",
        "Suite for src/adapters/deser.rs: text format parsing into reflected value trees.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = (case.run)();
        match (&case.expected, &got) {
            (Ok(fragment), Ok(value)) => {
                let type_name = value.reflect_type_name();
                if type_name != *fragment {
                    report.fail_case(format!("expected type name {fragment}, got {type_name}"));
                    continue;
                }
                match case.tree {
                    Some(tree) if !tree.matches(value.as_ref()) => {
                        report.fail_case(format!("expected tree {tree:?}, got another tree"));
                    }
                    _ => report.pass(title.clone()),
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
