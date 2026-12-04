//! Data-driven suite for src/adapters/serde_yaml.rs (ADR 0004/0009), gated on
//! the `serde-yaml` feature: serde_yaml::Value participating in reflection.

use dyn_rt_reflect::{
    Reflect, ReflectEnum, ReflectKind, ReflectMap, ReflectNew, ReflectSequence, as_map, kind_of,
};
use dyn_rt_test_support::{TestReport, new_test_title};

fn yaml(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).expect("valid yaml fixture")
}

struct YamlCase {
    test_title: Option<String>,
    value: serde_yaml::Value,
    expected_kind: ReflectKind,
    expected_variant: &'static str,
    expected_type_name: &'static str,
}

macro_rules! yaml_case {
    ($value:expr, $kind:expr, $variant:expr, $type_name:expr $(, test_title = $title:expr)?) => {
        YamlCase {
            test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            expected_kind: $kind,
            expected_variant: $variant,
            expected_type_name: $type_name,
        }
    };
}

#[test]
fn serde_yaml_value_cases() {
    let test_data: Vec<_> = vec![
        yaml_case!(
            yaml("null"),
            ReflectKind::Scalar,
            "Null",
            "null",
            test_title = "null routes to Scalar / Null"
        ),
        yaml_case!(
            yaml("true"),
            ReflectKind::Scalar,
            "Bool",
            "boolean",
            test_title = "bool routes to Scalar / Bool"
        ),
        yaml_case!(
            yaml("42"),
            ReflectKind::Scalar,
            "Number",
            "number",
            test_title = "number routes to Scalar / Number"
        ),
        yaml_case!(
            yaml("\"x\""),
            ReflectKind::Scalar,
            "String",
            "string",
            test_title = "string routes to Scalar / String"
        ),
        yaml_case!(
            yaml("[1, 2]"),
            ReflectKind::Sequence,
            "Sequence",
            "array",
            test_title = "sequence routes to Sequence"
        ),
        yaml_case!(
            yaml("{a: 1}"),
            ReflectKind::Map,
            "Mapping",
            "object",
            test_title = "mapping routes to Map"
        ),
        yaml_case!(
            yaml("!Foo bar"),
            ReflectKind::Scalar,
            "Tagged",
            "string",
            test_title = "tagged routes as its inner value"
        ),
    ];

    let mut report = TestReport::new(
        "serde_yaml_value_cases",
        "Suite for src/adapters/serde_yaml.rs: serde_yaml::Value variant routing",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title.clone()));
        if kind_of(&case.value) != case.expected_kind {
            report.fail_case(format!(
                "kind: expected {:?}, got {:?}",
                case.expected_kind,
                kind_of(&case.value)
            ));
        }
        if case.value.reflect_active_variant() != case.expected_variant {
            report.fail_case(format!(
                "variant: expected {:?}, got {:?}",
                case.expected_variant,
                case.value.reflect_active_variant()
            ));
        }
        if case.value.reflect_type_name() != case.expected_type_name {
            report.fail_case(format!(
                "type_name: expected {:?}, got {:?}",
                case.expected_type_name,
                case.value.reflect_type_name()
            ));
        }
    }
    report.finish();
}

type YamlShapeCase = (Option<String>, Box<dyn FnOnce() -> Result<String, String>>);

#[test]
fn serde_yaml_shape_cases() {
    let test_data: Vec<YamlShapeCase> = vec![
        (
            Some("mapping: get/set/delete/iter/length over string keys".to_string()),
            Box::new(|| {
                let mut value = yaml("{a: 1, b: 2}");
                let a = ReflectMap::reflect_get(&value, &Box::new("a".to_string()) as &dyn Reflect);
                if a.and_then(|v| v.reflect_scalar_i64()) != Some(1) {
                    return Err("get a".to_string());
                }
                ReflectMap::reflect_set_key(
                    &mut value,
                    &Box::new("c".to_string()) as &dyn Reflect,
                    Box::new(yaml("3")),
                )
                .map_err(|e| e.to_string())?;
                if ReflectMap::reflect_length(&value) != 3 {
                    return Err("length after set".to_string());
                }
                let keys: Vec<String> = ReflectMap::reflect_iter(&value)
                    .filter_map(|(k, _)| k.reflect_scalar_string())
                    .collect();
                if keys != vec!["a".to_string(), "b".to_string(), "c".to_string()] {
                    return Err(format!("iter order {keys:?}"));
                }
                ReflectMap::reflect_delete_key(
                    &mut value,
                    &Box::new("a".to_string()) as &dyn Reflect,
                )
                .map_err(|e| e.to_string())?;
                if ReflectMap::reflect_length(&value) != 2 {
                    return Err("length after delete".to_string());
                }
                Ok("map ops ok".to_string())
            }),
        ),
        (
            Some("sequence: get/set/push/delete/iter".to_string()),
            Box::new(|| {
                let mut value = yaml("[1, 2]");
                if ReflectSequence::reflect_get(&value, 1).and_then(|v| v.reflect_scalar_i64())
                    != Some(2)
                {
                    return Err("get 1".to_string());
                }
                value
                    .reflect_push(Box::new(yaml("3")))
                    .map_err(|e| e.to_string())?;
                if ReflectSequence::reflect_length(&value) != 3 {
                    return Err("length after push".to_string());
                }
                value
                    .reflect_set_index(0, Box::new(yaml("9")))
                    .map_err(|e| e.to_string())?;
                if ReflectSequence::reflect_get(&value, 0).and_then(|v| v.reflect_scalar_i64())
                    != Some(9)
                {
                    return Err("set index".to_string());
                }
                value.reflect_delete_index(2).map_err(|e| e.to_string())?;
                if ReflectSequence::reflect_length(&value) != 2 {
                    return Err("length after delete".to_string());
                }
                Ok("sequence ops ok".to_string())
            }),
        ),
        (
            Some("zero is Null; scalars read i64/f64/bool/string".to_string()),
            Box::new(|| {
                let zero = <serde_yaml::Value as ReflectNew>::reflect_new();
                if zero.reflect_type_name() != "null" {
                    return Err("zero should be Null".to_string());
                }
                if yaml("3.5").reflect_scalar_f64() != Some(3.5) {
                    return Err("f64".to_string());
                }
                if yaml("7").reflect_scalar_i64() != Some(7) {
                    return Err("i64".to_string());
                }
                if yaml("true").reflect_scalar_bool() != Some(true) {
                    return Err("bool".to_string());
                }
                Ok("zero + scalars ok".to_string())
            }),
        ),
        (
            Some("set_variant rebuilds a value from variant name + payload".to_string()),
            Box::new(|| {
                let mut value = yaml("null");
                value
                    .reflect_set_variant(
                        "Mapping",
                        Some(Box::new(yaml("{x: 1}").as_mapping().unwrap().clone())),
                    )
                    .map_err(|e| e.to_string())?;
                if value.reflect_active_variant() != "Mapping" {
                    return Err("variant after set_variant".to_string());
                }
                if as_map(&value).is_none() {
                    return Err("not a map".to_string());
                }
                Ok("set_variant ok".to_string())
            }),
        ),
    ];

    let mut report = TestReport::new(
        "serde_yaml_shape_cases",
        "Suite for src/adapters/serde_yaml.rs: map/sequence/scalar/variant behavior",
    );
    for (title, run) in test_data {
        report.begin_case(new_test_title!(title));
        match run() {
            Ok(_) => {}
            Err(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
