//! Data-driven suite for src/adapters/serde_json.rs (ADR 0004/0009), gated
//! on the `serde-json` feature: serde_json::Value participating in reflection.

use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectKind, as_map, as_sequence, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct SerdeJsonCase {
    test_title: Option<String>,
    value: serde_json::Value,
    expected_kind: ReflectKind,
    expected_variant: &'static str,
    expected_type_name: &'static str,
}

macro_rules! serde_json_case {
    ($value:expr, $kind:expr, $variant:expr, $type_name:expr $(, test_title = $title:expr)?) => {
        SerdeJsonCase {
test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            expected_kind: $kind,
            expected_variant: $variant,
            expected_type_name: $type_name,
        }
    };
}

#[test]
fn serde_json_value_cases() {
    let test_data: Vec<_> = vec![
        serde_json_case!(
            serde_json::json!(null),
            ReflectKind::Scalar,
            "Null",
            "null",
            test_title = "null routes to Scalar / Null variant"
        ),
        serde_json_case!(
            serde_json::json!(true),
            ReflectKind::Scalar,
            "Bool",
            "boolean",
            test_title = "bool routes to Scalar / Bool variant with payload"
        ),
        serde_json_case!(
            serde_json::json!(42),
            ReflectKind::Scalar,
            "Number",
            "number",
            test_title = "number routes to Scalar / Number variant"
        ),
        serde_json_case!(
            serde_json::json!("x"),
            ReflectKind::Scalar,
            "String",
            "string",
            test_title = "string routes to Scalar / String variant"
        ),
        serde_json_case!(
            serde_json::json!([1, 2]),
            ReflectKind::Sequence,
            "Array",
            "array",
            test_title = "array routes to Sequence / Array variant"
        ),
        serde_json_case!(
            serde_json::json!({"a": 1}),
            ReflectKind::Map,
            "Object",
            "object",
            test_title = "object routes to Map / Object variant"
        ),
    ];

    let mut report = TestReport::new(
        "serde_json_value_cases",
        "Data-driven suite for src/adapters/serde_json.rs (ADR 0004/0009), gated",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let r: &dyn Reflect = &case.value;
        if kind_of(r) != case.expected_kind {
            report.fail_case(format!(
                "kind: expected {:?}, got {:?}",
                case.expected_kind,
                kind_of(r)
            ));
        }
        if r.reflect_type_name() != case.expected_type_name {
            report.fail_case(format!(
                "type name: expected {:?}, got {:?}",
                case.expected_type_name,
                r.reflect_type_name()
            ));
        }
        let enumeration: &dyn ReflectEnum = &case.value;
        if enumeration.reflect_active_variant() != case.expected_variant {
            report.fail_case(format!(
                "variant: expected {:?}, got {:?}",
                case.expected_variant,
                enumeration.reflect_active_variant()
            ));
        }
    }

    // shape access: map get, sequence get, enum payload
    let object = serde_json::json!({"a": 1});
    let r: &dyn Reflect = &object;
    let map = as_map(r).expect("map");
    let got = map
        .reflect_get(&"a".to_string())
        .map(|v| v.reflect_type_name().to_string());
    if got.as_deref() != Some("number") {
        report.fail(
            "Test case shape access",
            format!("map get 'a': expected Some(\"number\"), got {got:?}"),
        );
    }
    let array = serde_json::json!([10, 20]);
    let r: &dyn Reflect = &array;
    let seq = as_sequence(r).expect("sequence");
    if seq.reflect_length() != 2
        || seq.reflect_get(1).map(|v| v.reflect_type_name()) != Some("number")
    {
        report.fail(
            "Test case shape access",
            format!(
                "sequence len/get: got len={}, [1]={:?}",
                seq.reflect_length(),
                seq.reflect_get(1).map(|v| v.reflect_type_name())
            ),
        );
    }
    let boolean = serde_json::json!(true);
    let payload = ReflectEnum::reflect_active_variant_payload(&boolean).expect("payload");
    if payload.reflect_as_any().downcast_ref::<bool>() != Some(&true) {
        report.fail(
            "Test case shape access",
            format!("Bool payload: got {:?}", payload.reflect_type_name()),
        );
    }

    report.finish();
}

// `Value` clone/apply suite (was scalar.rs): Value as reflected scalar/container.
mod value_clone_apply {
    //! Adapter suite for `src/adapters/scalar.rs`: scalar clone/apply, and
    //! clone/apply on `serde_json::Value` via the serde-json adapter
    //! (`src/adapters/serde_json.rs`, feature `serde-json`).

    use crate::common::{arr, error_kind, obj, value_of};
    use dyn_rt_reflect::Reflect;
    use dyn_rt_test_support::{TestReport, new_test_title};
    use serde_json::Value;

    enum CloneApplyOp {
        Clone {
            expected: Value,
        },
        Apply {
            source: Value,
            expected: Value,
        },
        ApplyMismatch {
            source: &'static str,
            expect_error: &'static str,
        },
    }

    struct ScalarCase {
        test_title: Option<String>,
        value: Value,
        op: CloneApplyOp,
    }

    macro_rules! scalar_case {
    ($value:expr, $op:expr $(, test_title = $title:expr)?) => {
        ScalarCase {
test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            op: $op,
        }
    };
}

    #[test]
    fn scalar_clone_apply() {
        let test_data: Vec<_> = vec![
            scalar_case!(
                obj(vec![("a", arr(vec![1i64.into(), 2i64.into()]))]),
                CloneApplyOp::Clone {
                    expected: obj(vec![("a", arr(vec![1i64.into(), 2i64.into()]))])
                },
                test_title = "clone of object is deep and equal"
            ),
            scalar_case!(
                Value::from(5i64),
                CloneApplyOp::Clone {
                    expected: 5i64.into()
                },
                test_title = "clone of scalar"
            ),
            scalar_case!(
                arr(vec![1i64.into(), "x".into()]),
                CloneApplyOp::Clone {
                    expected: arr(vec![1i64.into(), "x".into()])
                },
                test_title = "clone of array"
            ),
            scalar_case!(
                obj(vec![("a", 1i64.into())]),
                CloneApplyOp::Apply {
                    source: obj(vec![("a", 1i64.into()), ("b", 2i64.into())]),
                    expected: obj(vec![("a", 1i64.into()), ("b", 2i64.into())]),
                },
                test_title = "apply copies structurally"
            ),
            scalar_case!(
                obj(vec![("a", 1i64.into())]),
                CloneApplyOp::ApplyMismatch {
                    source: "hello",
                    expect_error: "ShapeMismatch"
                },
                test_title = "apply with wrong concrete type fails"
            ),
        ];

        let mut report = TestReport::new(
            "scalar_clone_apply",
            "Adapter suite for `src/adapters/scalar.rs`: scalar clone/apply, and",
        );
        for case in &test_data {
            let title = new_test_title!(case.test_title);
            report.begin_case(title.clone());
            let mut value = case.value.clone();

            match &case.op {
                CloneApplyOp::Clone { expected } => {
                    let reflected: &dyn Reflect = &value;
                    let cloned = reflected.reflect_clone();
                    let got = value_of(cloned.as_ref());
                    if got != expected {
                        report.fail_case(format!("clone: expected {expected:?}, got {got:?}"));
                    }
                }
                CloneApplyOp::Apply { source, expected } => {
                    let source_ref: &dyn Reflect = source;
                    match value.reflect_apply(source_ref) {
                        Ok(()) => {
                            if value != *expected {
                                report.fail_case(format!(
                                    "apply: expected {expected:?}, got {value:?}"
                                ));
                            }
                        }
                        Err(err) => report
                            .fail_case(format!("apply: unexpected error {}", error_kind(&err))),
                    }
                }
                CloneApplyOp::ApplyMismatch {
                    source,
                    expect_error,
                } => {
                    let source_string = source.to_string();
                    let source_ref: &dyn Reflect = &source_string;
                    match value.reflect_apply(source_ref) {
                        Err(err) if error_kind(&err) == *expect_error => {}
                        other => report.fail_case(format!(
                            "apply mismatch: expected error {expect_error}, got {other:?}"
                        )),
                    }
                }
            }
        }
        report.finish();
    }
}

// `Value` sequence suite (was sequence.rs): ReflectSequence on Value arrays.
mod value_sequence {
    //! Adapter suite for `src/adapters/sequence.rs` / the serde-json adapter:
    //! ReflectSequence on `serde_json::Value` arrays and Vec<T>.

    use crate::common::{arr, error_kind, obj, value_of};
    use dyn_rt_reflect::{Reflect, ReflectError, ReflectRefMut, as_sequence};
    use dyn_rt_test_support::{TestReport, new_test_title};
    use serde_json::Value;

    enum SeqOp {
        Get {
            index: usize,
            expected: Option<Value>,
        },
        Len(usize),
        Set {
            index: usize,
            set: Value,
            expected: Option<Value>,
            expect_error: Option<&'static str>,
        },
        Push {
            set: Value,
            expected: Option<Value>,
            expect_error: Option<&'static str>,
        },
        Delete {
            index: usize,
            expected: Option<Value>,
            expect_error: Option<&'static str>,
        },
    }

    struct SeqCase {
        test_title: Option<String>,
        value: Value,
        op: SeqOp,
    }

    macro_rules! seq_case {
    ($value:expr, $op:expr $(, test_title = $title:expr)?) => {
        SeqCase {
test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            op: $op,
        }
    };
}

    /// Run a mutating sequence op, returning Ok(()) on success or the error kind.
    fn run_mutating(value: &mut Value, op: &SeqOp) -> Result<(), &'static str> {
        let type_name = value.reflect_type_name().to_string();
        let result = match value.reflect_ref_mut() {
            ReflectRefMut::Sequence(s) => match op {
                SeqOp::Set { index, set, .. } => s.reflect_set_index(*index, Box::new(set.clone())),
                SeqOp::Push { set, .. } => s.reflect_push(Box::new(set.clone())),
                SeqOp::Delete { index, .. } => s.reflect_delete_index(*index),
                _ => unreachable!("not a mutating op"),
            },
            _ => Err(ReflectError::UnsupportedOperation {
                operation: "sequence op",
                type_name,
            }),
        };
        result.map_err(|err| error_kind(&err))
    }

    #[test]
    fn value_sequence_ops() {
        let test_data: Vec<_> = vec![
            seq_case!(
                arr(vec![10i64.into(), 20i64.into(), 30i64.into()]),
                SeqOp::Get {
                    index: 1,
                    expected: Some(20i64.into())
                },
                test_title = "sequence get"
            ),
            seq_case!(
                arr(vec![10i64.into()]),
                SeqOp::Get {
                    index: 5,
                    expected: None
                },
                test_title = "sequence get out of bounds"
            ),
            seq_case!(
                arr(vec![10i64.into(), 20i64.into()]),
                SeqOp::Len(2),
                test_title = "sequence len"
            ),
            seq_case!(
                arr(vec![10i64.into(), 20i64.into()]),
                SeqOp::Set {
                    index: 0,
                    set: 99i64.into(),
                    expected: Some(arr(vec![99i64.into(), 20i64.into()])),
                    expect_error: None
                },
                test_title = "sequence set replaces"
            ),
            seq_case!(
                arr(vec![10i64.into()]),
                SeqOp::Set {
                    index: 3,
                    set: 1i64.into(),
                    expected: None,
                    expect_error: Some("IndexOutOfBounds")
                },
                test_title = "sequence set out of bounds fails"
            ),
            seq_case!(
                arr(vec![10i64.into()]),
                SeqOp::Push {
                    set: 20i64.into(),
                    expected: Some(arr(vec![10i64.into(), 20i64.into()])),
                    expect_error: None
                },
                test_title = "sequence push appends"
            ),
            seq_case!(
                arr(vec![10i64.into(), 20i64.into(), 30i64.into()]),
                SeqOp::Delete {
                    index: 1,
                    expected: Some(arr(vec![10i64.into(), 30i64.into()])),
                    expect_error: None
                },
                test_title = "sequence delete shifts elements"
            ),
            seq_case!(
                obj(vec![("a", 1i64.into())]),
                SeqOp::Push {
                    set: 20i64.into(),
                    expected: None,
                    expect_error: Some("UnsupportedOperation")
                },
                test_title = "sequence push on a map fails"
            ),
            seq_case!(
                Value::from(5i64),
                SeqOp::Get {
                    index: 0,
                    expected: None
                },
                test_title = "sequence get on a scalar"
            ),
        ];

        let mut report = TestReport::new(
            "value_sequence_ops",
            "Adapter suite for `src/adapters/sequence.rs` / serde-json adapter:",
        );
        for case in &test_data {
            let title = new_test_title!(case.test_title);
            report.begin_case(title.clone());
            let mut value = case.value.clone();
            let reflected: &dyn Reflect = &value;

            match &case.op {
                SeqOp::Get { index, expected } => {
                    let result = as_sequence(reflected).and_then(|s| s.reflect_get(*index));
                    let got = result.map(value_of);
                    if got != expected.as_ref() {
                        report.fail_case(format!(
                            "get [{index}]: expected {expected:?}, got {got:?}"
                        ));
                    }
                }
                SeqOp::Len(expected) => {
                    let seq = as_sequence(reflected).expect("sequence expected");
                    if seq.reflect_length() != *expected {
                        report.fail_case(format!(
                            "len: expected {expected}, got {}",
                            seq.reflect_length()
                        ));
                    }
                }
                SeqOp::Set {
                    index,
                    expected,
                    expect_error,
                    ..
                } => match run_mutating(&mut value, &case.op) {
                    Ok(()) => {
                        if Some(&value) != expected.as_ref() {
                            report.fail_case(format!(
                                "set [{index}]: expected {expected:?}, got {value:?}"
                            ));
                        }
                    }
                    Err(got) => match expect_error {
                        Some(expected_error) if got == *expected_error => {}
                        _ => report.fail_case(format!(
                            "set [{index}]: expected error {expect_error:?}, got {got:?}"
                        )),
                    },
                },
                SeqOp::Push {
                    expected,
                    expect_error,
                    ..
                } => match run_mutating(&mut value, &case.op) {
                    Ok(()) => {
                        if Some(&value) != expected.as_ref() {
                            report.fail_case(format!("push: expected {expected:?}, got {value:?}"));
                        }
                    }
                    Err(got) => match expect_error {
                        Some(expected_error) if got == *expected_error => {}
                        _ => report.fail_case(format!(
                            "push: expected error {expect_error:?}, got {got:?}"
                        )),
                    },
                },
                SeqOp::Delete {
                    index,
                    expected,
                    expect_error,
                } => match run_mutating(&mut value, &case.op) {
                    Ok(()) => {
                        if Some(&value) != expected.as_ref() {
                            report.fail_case(format!(
                                "delete [{index}]: expected {expected:?}, got {value:?}"
                            ));
                        }
                    }
                    Err(got) => match expect_error {
                        Some(expected_error) if got == *expected_error => {}
                        _ => report.fail_case(format!(
                            "delete [{index}]: expected error {expect_error:?}, got {got:?}"
                        )),
                    },
                },
            }
        }
        report.finish();
    }

    // ---------------------------------------------------------------------------
    // fixed-size arrays [T; N] (src/adapters/sequence.rs): sequence shape,
    // in-place set, push/delete unsupported
    // ---------------------------------------------------------------------------
}

// `Value` map suite (was map.rs): ReflectMap on Value objects.
mod value_map {
    //! Adapter suite for `src/adapters/map.rs` / the serde-json adapter:
    //! ReflectMap on `serde_json::Value` objects.

    use crate::common::{error_kind, obj, value_of};
    use dyn_rt_reflect::{Reflect, ReflectError, ReflectRefMut, as_map};
    use dyn_rt_test_support::{TestReport, new_test_title};
    use serde_json::{Value, json};

    enum MapOp {
        Get {
            key: &'static str,
            expected: Option<Value>,
        },
        Contains {
            key: &'static str,
            expected: bool,
        },
        Set {
            key: &'static str,
            set: Value,
            expected: Option<Value>,
            expect_error: Option<&'static str>,
        },
        Delete {
            key: &'static str,
            expected: Option<Value>,
            expect_error: Option<&'static str>,
        },
        Keys(Vec<&'static str>),
        Len(usize),
    }

    struct MapCase {
        test_title: Option<String>,
        value: Value,
        op: MapOp,
    }

    macro_rules! map_case {
    ($value:expr, $op:expr $(, test_title = $title:expr)?) => {
        MapCase {
test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            op: $op,
        }
    };
}

    #[test]
    fn value_map_ops() {
        let test_data: Vec<_> = vec![
            map_case!(
                obj(vec![("a", 1i64.into()), ("b", "x".into())]),
                MapOp::Get {
                    key: "a",
                    expected: Some(1i64.into())
                },
                test_title = "map get existing key"
            ),
            map_case!(
                obj(vec![("a", 1i64.into())]),
                MapOp::Get {
                    key: "zz",
                    expected: None
                },
                test_title = "map get missing key"
            ),
            map_case!(
                obj(vec![("a", 1i64.into())]),
                MapOp::Contains {
                    key: "a",
                    expected: true
                },
                test_title = "map contains existing key"
            ),
            map_case!(
                obj(vec![("a", 1i64.into())]),
                MapOp::Contains {
                    key: "zz",
                    expected: false
                },
                test_title = "map contains missing key"
            ),
            map_case!(
                obj(vec![("a", 1i64.into())]),
                MapOp::Set {
                    key: "b",
                    set: 2i64.into(),
                    expected: Some(obj(vec![("a", 1i64.into()), ("b", 2i64.into())])),
                    expect_error: None
                },
                test_title = "map set new key appends"
            ),
            map_case!(
                obj(vec![("a", 1i64.into()), ("b", 2i64.into())]),
                MapOp::Set {
                    key: "a",
                    set: 9i64.into(),
                    expected: Some(obj(vec![("a", 9i64.into()), ("b", 2i64.into())])),
                    expect_error: None
                },
                test_title = "map set existing key replaces in place"
            ),
            map_case!(
                obj(vec![("a", 1i64.into()), ("b", 2i64.into())]),
                MapOp::Delete {
                    key: "a",
                    expected: Some(obj(vec![("b", 2i64.into())])),
                    expect_error: None
                },
                test_title = "map delete existing key"
            ),
            map_case!(
                obj(vec![("a", 1i64.into())]),
                MapOp::Delete {
                    key: "zz",
                    expected: None,
                    expect_error: Some("KeyNotFound")
                },
                test_title = "map delete missing key errors KeyNotFound"
            ),
            map_case!(
                obj(vec![("b", 1i64.into()), ("a", 2i64.into())]),
                MapOp::Keys(vec!["b", "a"]),
                test_title = "map keys iterate in insertion order (serde_json preserve_order)"
            ),
            map_case!(
                obj(vec![("a", 1i64.into()), ("b", 2i64.into())]),
                MapOp::Len(2),
                test_title = "map len"
            ),
            map_case!(
                Value::from(1i64),
                MapOp::Set {
                    key: "a",
                    set: 2i64.into(),
                    expected: None,
                    expect_error: Some("UnsupportedOperation")
                },
                test_title = "map set on a scalar fails"
            ),
            map_case!(
                json!([1, 2]),
                MapOp::Get {
                    key: "a",
                    expected: None
                },
                test_title = "map get on a sequence fails"
            ),
        ];

        let mut report = TestReport::new(
            "value_map_ops",
            "Adapter suite for `src/adapters/map.rs` / the serde-json adapter:",
        );
        for case in &test_data {
            let title = new_test_title!(case.test_title);
            report.begin_case(title.clone());
            let mut value = case.value.clone();
            let reflected: &dyn Reflect = &value;

            match &case.op {
                MapOp::Get { key, expected } => {
                    let key = key.to_string();
                    let result = as_map(reflected).and_then(|m| m.reflect_get(&key));
                    let got = result.map(value_of);
                    if got != expected.as_ref() {
                        report
                            .fail_case(format!("get {key:?}: expected {expected:?}, got {got:?}"));
                    }
                }
                MapOp::Contains { key, expected } => {
                    let key = key.to_string();
                    let map = as_map(reflected).expect("map expected");
                    if map.reflect_contains_key(&key) != *expected {
                        report.fail_case(format!(
                            "contains {key:?}: expected {expected}, got {}",
                            map.reflect_contains_key(&key)
                        ));
                    }
                }
                MapOp::Set {
                    key,
                    set,
                    expected,
                    expect_error,
                } => {
                    let key = key.to_string();
                    let type_name = value.reflect_type_name().to_string();
                    let result = match value.reflect_ref_mut() {
                        ReflectRefMut::Map(m) => m.reflect_set_key(&key, Box::new(set.clone())),
                        _ => Err(ReflectError::UnsupportedOperation {
                            operation: "reflect_set_key",
                            type_name,
                        }),
                    };
                    match expect_error {
                        Some(expected_error) => match &result {
                            Err(err) if error_kind(err) == *expected_error => {}
                            other => report.fail_case(format!(
                                "set {key:?}: expected error {expected_error}, got {other:?}"
                            )),
                        },
                        None => match result {
                            Ok(()) => {
                                if Some(&value) != expected.as_ref() {
                                    report.fail_case(format!(
                                        "set {key:?}: expected {expected:?}, got {value:?}"
                                    ));
                                }
                            }
                            Err(err) => report.fail_case(format!(
                                "set {key:?}: unexpected error {}",
                                error_kind(&err)
                            )),
                        },
                    }
                }
                MapOp::Delete {
                    key,
                    expected,
                    expect_error,
                } => {
                    let key = key.to_string();
                    let type_name = value.reflect_type_name().to_string();
                    let result = match value.reflect_ref_mut() {
                        ReflectRefMut::Map(m) => m.reflect_delete_key(&key),
                        _ => Err(ReflectError::UnsupportedOperation {
                            operation: "reflect_delete_key",
                            type_name,
                        }),
                    };
                    match expect_error {
                        Some(expected_error) => match &result {
                            Err(err) if error_kind(err) == *expected_error => {}
                            other => report.fail_case(format!(
                                "delete {key:?}: expected error {expected_error}, got {other:?}"
                            )),
                        },
                        None => match result {
                            Ok(()) => {
                                if Some(&value) != expected.as_ref() {
                                    report.fail_case(format!(
                                        "delete {key:?}: expected {expected:?}, got {value:?}"
                                    ));
                                }
                            }
                            Err(err) => report.fail_case(format!(
                                "delete {key:?}: unexpected error {}",
                                error_kind(&err)
                            )),
                        },
                    }
                }
                MapOp::Keys(expected) => {
                    let map = as_map(reflected).expect("map expected");
                    let keys: Vec<String> = map
                        .reflect_iter_keys()
                        .map(|k| {
                            k.reflect_as_any()
                                .downcast_ref::<String>()
                                .expect("string key")
                                .clone()
                        })
                        .collect();
                    let expected: Vec<String> = expected.iter().map(|k| k.to_string()).collect();
                    if keys != expected {
                        report.fail_case(format!("keys: expected {expected:?}, got {keys:?}"));
                    }
                }
                MapOp::Len(expected) => {
                    let map = as_map(reflected).expect("map expected");
                    if map.reflect_length() != *expected {
                        report.fail_case(format!(
                            "len: expected {expected}, got {}",
                            map.reflect_length()
                        ));
                    }
                }
            }
        }
        report.finish();
    }
}
