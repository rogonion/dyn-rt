//! Data-driven suite for src/adapters/serde_toml.rs (ADR 0004/0009), gated on
//! the `serde-toml` feature: toml::Value participating in reflection.

use dyn_rt_reflect::{
    Reflect, ReflectEnum, ReflectKind, ReflectMap, ReflectNew, ReflectSequence, as_map, kind_of,
};
use dyn_rt_test_support::{TestReport, new_test_title};

fn toml_value(text: &str) -> toml::Value {
    toml::from_str(text).expect("valid toml fixture")
}

struct TomlCase {
    test_title: Option<String>,
    value: toml::Value,
    expected_kind: ReflectKind,
    expected_variant: &'static str,
    expected_type_name: &'static str,
}

macro_rules! toml_case {
    ($value:expr, $kind:expr, $variant:expr, $type_name:expr $(, test_title = $title:expr)?) => {
        TomlCase {
            test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            expected_kind: $kind,
            expected_variant: $variant,
            expected_type_name: $type_name,
        }
    };
}

#[test]
fn serde_toml_value_cases() {
    let test_data: Vec<_> = vec![
        toml_case!(
            toml::Value::String("x".to_string()),
            ReflectKind::Scalar,
            "String",
            "string",
            test_title = "string routes to Scalar / String"
        ),
        toml_case!(
            toml::Value::Integer(42),
            ReflectKind::Scalar,
            "Integer",
            "integer",
            test_title = "integer routes to Scalar / Integer"
        ),
        toml_case!(
            toml::Value::Float(3.5),
            ReflectKind::Scalar,
            "Float",
            "float",
            test_title = "float routes to Scalar / Float"
        ),
        toml_case!(
            toml::Value::Boolean(true),
            ReflectKind::Scalar,
            "Boolean",
            "boolean",
            test_title = "boolean routes to Scalar / Boolean"
        ),
        toml_case!(
            toml::Value::Datetime("1979-05-27T07:32:00Z".parse().unwrap()),
            ReflectKind::Scalar,
            "Datetime",
            "datetime",
            test_title = "datetime routes to Scalar / Datetime"
        ),
        toml_case!(
            toml::Value::Array(vec![toml::Value::Integer(1), toml::Value::Integer(2)]),
            ReflectKind::Sequence,
            "Array",
            "array",
            test_title = "array routes to Sequence"
        ),
        toml_case!(
            toml_value("[t]\na = 1"),
            ReflectKind::Map,
            "Table",
            "table",
            test_title = "table routes to Map"
        ),
    ];

    let mut report = TestReport::new(
        "serde_toml_value_cases",
        "Suite for src/adapters/serde_toml.rs: toml::Value variant routing",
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

type TomlShapeCase = (Option<String>, Box<dyn FnOnce() -> Result<String, String>>);

#[test]
fn serde_toml_shape_cases() {
    let test_data: Vec<TomlShapeCase> = vec![
        (
            Some("table: get/set/delete/iter/length over string keys, insertion order kept".to_string()),
            Box::new(|| {
                let mut value = toml_value("b = 2\na = 1");
                let a = ReflectMap::reflect_get(&value, &Box::new("a".to_string()) as &dyn Reflect);
                if a.and_then(|v| v.reflect_scalar_i64()) != Some(1) {
                    return Err("get a".to_string());
                }
                ReflectMap::reflect_set_key(
                    &mut value,
                    &Box::new("c".to_string()) as &dyn Reflect,
                    Box::new(toml::Value::Integer(3)),
                )
                .map_err(|e| e.to_string())?;
                let keys: Vec<String> = ReflectMap::reflect_iter(&value)
                    .filter_map(|(k, _)| k.reflect_scalar_string())
                    .collect();
                // the fixture is a table containing key "t"; the set went into the root table
                if keys != vec!["b".to_string(), "a".to_string(), "c".to_string()] {
                    return Err(format!("iter keys {keys:?}"));
                }
                ReflectMap::reflect_delete_key(&mut value, &Box::new("c".to_string()) as &dyn Reflect)
                    .map_err(|e| e.to_string())?;
                if ReflectMap::reflect_get(&value, &Box::new("c".to_string()) as &dyn Reflect).is_some() {
                    return Err("c should be gone".to_string());
                }
                Ok("table ops ok".to_string())
            }),
        ),
        (
            Some("array: get/push/set/delete".to_string()),
            Box::new(|| {
                let mut value = toml::Value::Array(vec![toml::Value::Integer(1), toml::Value::Integer(2)]);
                if ReflectSequence::reflect_get(&value, 0).and_then(|v| v.reflect_scalar_i64()) != Some(1) {
                    return Err("get 0".to_string());
                }
                value
                    .reflect_push(Box::new(toml::Value::Integer(3)))
                    .map_err(|e| e.to_string())?;
                value
                    .reflect_set_index(0, Box::new(toml::Value::Integer(9)))
                    .map_err(|e| e.to_string())?;
                if ReflectSequence::reflect_get(&value, 0).and_then(|v| v.reflect_scalar_i64()) != Some(9) {
                    return Err("set index".to_string());
                }
                value.reflect_delete_index(2).map_err(|e| e.to_string())?;
                if ReflectSequence::reflect_length(&value) != 2 {
                    return Err("length after delete".to_string());
                }
                Ok("array ops ok".to_string())
            }),
        ),
        (
            Some("zero is an empty table (toml has no null); scalars read i64/f64/bool/string; datetime renders".to_string()),
            Box::new(|| {
                let zero = <toml::Value as ReflectNew>::reflect_new();
                let zero: &dyn Reflect = &*zero;
                let zero_ref = zero.reflect_as_any().downcast_ref::<toml::Value>().expect("zero is a toml::Value");
                if zero_ref.reflect_active_variant() != "Table" || ReflectMap::reflect_length(zero_ref) != 0 {
                    return Err("zero should be an empty table".to_string());
                }
                if toml::Value::Integer(7).reflect_scalar_i64() != Some(7) {
                    return Err("i64".to_string());
                }
                if toml::Value::Float(3.5).reflect_scalar_f64() != Some(3.5) {
                    return Err("f64".to_string());
                }
                if toml::Value::Boolean(true).reflect_scalar_bool() != Some(true) {
                    return Err("bool".to_string());
                }
                if toml::Value::Datetime("1979-05-27".parse().unwrap()).reflect_scalar_string().is_none() {
                    return Err("datetime string".to_string());
                }
                Ok("zero + scalars ok".to_string())
            }),
        ),
        (
            Some("set_variant rebuilds a value from variant name + payload".to_string()),
            Box::new(|| {
                let mut value = toml::Value::Integer(0);
                value
                    .reflect_set_variant("Table", Some(Box::new(toml_value("x = 1").as_table().unwrap().clone())))
                    .map_err(|e| e.to_string())?;
                if value.reflect_active_variant() != "Table" || as_map(&value).is_none() {
                    return Err("variant after set_variant".to_string());
                }
                Ok("set_variant ok".to_string())
            }),
        ),
    ];

    let mut report = TestReport::new(
        "serde_toml_shape_cases",
        "Suite for src/adapters/serde_toml.rs: table/array/scalar/variant behavior",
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
