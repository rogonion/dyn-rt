//! Data-driven suite for src/adapters/extensions/deser.rs (ADR 0004/0009):
//! text -> reflect-able value tree helpers for json / yaml / toml.

use dyn_rt_reflect::adapters::extensions::deser::{
    from_json_str, from_str_by_format, from_toml_str, from_yaml_str,
};
use dyn_rt_reflect::{Reflect, kind_of};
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

/// Renders a parsed tree as `kind|stable_string`.
fn render(value: Box<dyn Reflect>) -> String {
    format!("{}|{}", kind_of(&*value), value.reflect_stable_string())
}

#[test]
fn deser_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || render(from_json_str(r#"{"a": 1, "b": [true, "x"]}"#).unwrap()),
            "map|{a:1,b:[true|x]}",
            test_title = "json object parses into a reflect-able map"
        ),
        case!(
            || render(from_yaml_str("a: 1\nb:\n  - true\n  - x\n", false).unwrap()),
            "map|{a:1,b:[true|x]}",
            test_title = "yaml normalized (native=false) shares the json tree shape"
        ),
        case!(
            || render(
                from_toml_str("name = \"rust-fn\"\ntags = [\"fn\", \"local\"]\n", false).unwrap()
            ),
            "map|{name:rust-fn,tags:[fn|local]}",
            test_title = "toml normalized (native=false) parses into a map"
        ),
        case!(
            || render(from_toml_str("name = \"rust-fn\"\n", true).unwrap()),
            "map|{name:rust-fn}",
            test_title = "toml native keeps the toml::Value tree"
        ),
        case!(
            || render(from_str_by_format("json", "[1, 2]", false).unwrap()),
            "sequence|[1|2]",
            test_title = "from_str_by_format dispatches on json"
        ),
        case!(
            || render(from_str_by_format("yaml", "- 1\n- 2\n", false).unwrap()),
            "sequence|[1|2]",
            test_title = "from_str_by_format dispatches on yaml"
        ),
        case!(
            || render(from_str_by_format("toml", "x = 1\n", false).unwrap()),
            "map|{x:1}",
            test_title = "from_str_by_format dispatches on toml"
        ),
        case!(
            || from_str_by_format("xml", "<a/>", false)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "unsupported operation 'deserialize format' for type 'xml'",
            test_title = "unknown format is an UnsupportedOperation error"
        ),
        case!(
            || from_json_str("{not json")
                .err()
                .map(|e| e
                    .to_string()
                    .split(" in \"")
                    .next()
                    .unwrap_or("?")
                    .replace('\n', " | ")
                    .trim_end_matches(" | ")
                    .trim_end()
                    .to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "deserialization failed: json: key must be a string at line 1 column 2",
            test_title = "invalid json reports DeserializationFailed with the text"
        ),
        case!(
            || from_toml_str("= bad", false)
                .err()
                .map(|e| e
                    .to_string()
                    .split(" in \"")
                    .next()
                    .unwrap_or("?")
                    .replace('\n', " | ")
                    .trim_end_matches(" | ")
                    .trim_end()
                    .to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "deserialization failed: toml: TOML parse error at line 1, column 1 |   | | 1 | = bad |   | ^ | invalid key",
            test_title = "invalid toml reports DeserializationFailed"
        ),
    ];
    let mut report = TestReport::new(
        "deser_cases",
        "reflect adapters extensions deser: from_json_str / from_yaml_str / from_toml_str / from_str_by_format (src/adapters/extensions/deser.rs)",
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
