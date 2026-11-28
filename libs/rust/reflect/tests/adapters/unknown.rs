//! Adapter suite for `src/adapters/unknown.rs`: base-Reflect-only types route
//! to the Unknown kind.

use std::any::Any;
use std::time::Duration;

use crate::common::error_kind;
use dyn_rt_reflect::{
    Reflect, ReflectError, ReflectKind, ReflectRef, ReflectRefMut, as_enum, as_indirection, as_map,
    as_scalar, as_sequence, as_struct, as_unknown, as_unknown_mut, children, kind_of,
};
use dyn_rt_test_support::{TestReport, new_test_title};

struct UnknownCase {
    test_title: Option<String>,
    value: Duration,
}

macro_rules! unknown_case {
    ($value:expr $(, test_title = $title:expr)?) => {
        UnknownCase {
test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
        }
    };
}

#[test]
fn duration_is_unknown() {
    let test_data: Vec<_> = vec![unknown_case!(
        Duration::from_secs(5),
        test_title = "Duration routes to Unknown"
    )];

    let mut report = TestReport::new(
        "duration_is_unknown",
        "Adapter suite for `src/adapters/unknown.rs`: base-Reflect-only types route",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let reflected: &dyn Reflect = &case.value;
        if kind_of(reflected) != ReflectKind::Unknown {
            report.fail_case(format!(
                "kind: expected Unknown, got {:?}",
                kind_of(reflected)
            ));
        }
        if as_unknown(reflected).is_none() {
            report.fail_case("as_unknown returned None");
        }
        if !children(reflected).is_empty() {
            report.fail_case("unknown has children");
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// Inline tests for the Unknown fallback on a custom type (ADR 0004 tier 3): a
// custom type implementing only the base `Reflect` trait is not expressible
// as a plain in-code datum for the shared suites — explicit reason for inline.
// ---------------------------------------------------------------------------

/// A custom type with no shape trait — the `Unknown` fallback case.
struct Foreign {
    label: String,
}

impl Reflect for Foreign {
    fn reflect_type_name(&self) -> &'static str {
        "Foreign"
    }

    fn reflect_stable_string(&self) -> String {
        dyn_rt_reflect::application::stable_string(self)
    }

    fn reflect_ref(&self) -> ReflectRef<'_> {
        ReflectRef::Unknown(self)
    }

    fn reflect_ref_mut(&mut self) -> ReflectRefMut<'_> {
        ReflectRefMut::Unknown(self)
    }

    fn reflect_clone(&self) -> Box<dyn Reflect> {
        Box::new(Foreign {
            label: self.label.clone(),
        })
    }

    fn reflect_apply(&mut self, value: &dyn Reflect) -> Result<(), ReflectError> {
        let source = value
            .reflect_as_any()
            .downcast_ref::<Foreign>()
            .ok_or_else(|| ReflectError::ShapeMismatch {
                operation: "reflect_apply",
                target: "Foreign".to_string(),
                source: value.reflect_type_name().to_string(),
            })?;
        self.label = source.label.clone();
        Ok(())
    }

    fn reflect_as_any(&self) -> &dyn Any {
        self
    }

    fn reflect_as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn reflect_into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }

    fn reflect_kind() -> ReflectKind {
        ReflectKind::Unknown
    }
}

#[test]
fn unknown_kind_routes_to_base_reflect_only() {
    let value = Foreign {
        label: "x".to_string(),
    };
    let value: &dyn Reflect = &value;

    assert_eq!(kind_of(value), ReflectKind::Unknown);
    assert_eq!(Foreign::reflect_kind(), ReflectKind::Unknown);
    assert_eq!(value.reflect_ref().kind(), ReflectKind::Unknown);

    // The unknown downcast works; every shape downcast is None.
    assert!(as_unknown(value).is_some());
    assert!(as_scalar(value).is_none());
    assert!(as_sequence(value).is_none());
    assert!(as_map(value).is_none());
    assert!(as_struct(value).is_none());
    assert!(as_enum(value).is_none());
    assert!(as_indirection(value).is_none());

    // Unknowns have no children and clone through the base trait.
    assert!(children(value).is_empty());
    let cloned = value.reflect_clone();
    assert_eq!(kind_of(cloned.as_ref()), ReflectKind::Unknown);
    assert_eq!(cloned.reflect_type_name(), "Foreign");
}

#[test]
fn unknown_kind_supports_mut_routing_and_apply() {
    let mut value = Foreign {
        label: "before".to_string(),
    };
    let source = Foreign {
        label: "after".to_string(),
    };
    let value: &mut dyn Reflect = &mut value;

    assert!(matches!(value.reflect_ref_mut(), ReflectRefMut::Unknown(_)));
    assert!(as_unknown_mut(value).is_some());
    value.reflect_apply(&source).unwrap();
    let concrete = value.reflect_as_any().downcast_ref::<Foreign>().unwrap();
    assert_eq!(concrete.label, "after");

    // apply from a non-Foreign type is a ShapeMismatch, not a panic
    let other = 1i64;
    let other: &dyn Reflect = &other;
    let result = value.reflect_apply(other);
    assert_eq!(error_kind(&result.unwrap_err()), "ShapeMismatch");
}

// ---------------------------------------------------------------------------
// Native: the blanket opaque carrier (ADR 0011) — any 'static + Send + Sync
// value rides as Unknown without the inner type implementing Reflect.
// ---------------------------------------------------------------------------

use std::collections::HashMap;
use std::sync::Arc;

use dyn_rt_reflect::adapters::unknown::Native;

fn add(a: i64, b: i64) -> i64 {
    a + b
}

struct NativeCase {
    test_title: Option<String>,
    make: fn() -> Native,
    expected_type_contains: &'static str,
    check: fn(&Native) -> bool,
}

macro_rules! native_case {
    ($make:expr, $type_contains:expr, $check:expr $(, test_title = $title:expr)?) => {
        NativeCase {
            test_title: None $(.or(Some($title.to_string())))?,
            make: $make,
            expected_type_contains: $type_contains,
            check: $check,
        }
    };
}

#[test]
fn native_wraps_any_value_as_unknown() {
    let test_data: Vec<_> = vec![
        native_case!(
            || Native::new(42i64),
            "i64",
            |n| n.downcast_ref::<i64>() == Some(&42),
            test_title = "i64 payload: kind Unknown, downcast works"
        ),
        native_case!(
            || Native::new(String::from("hello")),
            "String",
            |n| n.downcast_ref::<String>().map(|s| s.as_str()) == Some("hello"),
            test_title = "String payload downcasts"
        ),
        native_case!(
            || Native::new(add as fn(i64, i64) -> i64),
            "fn",
            |n| n.downcast_ref::<fn(i64, i64) -> i64>().map(|f| f(1, 2)) == Some(3),
            test_title = "fn pointer payload is callable after downcast"
        ),
        native_case!(
            || Native::new(Arc::new(|| 7i64) as Arc<dyn Fn() -> i64 + Send + Sync>),
            "Fn",
            |n| n
                .downcast_ref::<Arc<dyn Fn() -> i64 + Send + Sync>>()
                .map(|f| f())
                == Some(7),
            test_title = "closure (Arc<dyn Fn>) payload is callable after downcast"
        ),
    ];

    let mut report = TestReport::new(
        "native_wraps_any_value_as_unknown",
        "Adapter suite for `src/adapters/unknown.rs`: Native wraps any 'static + Send + Sync value as Unknown",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let native = (case.make)();
        let reflected: &dyn Reflect = &native;
        if kind_of(reflected) != ReflectKind::Unknown {
            report.fail_case(format!(
                "kind: expected Unknown, got {:?}",
                kind_of(reflected)
            ));
        }
        if as_unknown(reflected).is_none() {
            report.fail_case("as_unknown returned None");
        }
        if !children(reflected).is_empty() {
            report.fail_case("unknown has children");
        }
        if !reflected
            .reflect_type_name()
            .contains(case.expected_type_contains)
        {
            report.fail_case(format!(
                "type name: expected to contain {:?}, got {:?}",
                case.expected_type_contains,
                reflected.reflect_type_name()
            ));
        }
        if !(case.check)(&native) {
            report.fail_case("payload downcast check failed");
        }
    }
    report.finish();
}

struct NativeApplyCase {
    test_title: Option<String>,
    source: fn() -> Box<dyn Reflect>,
    expect_ok: bool,
    expected_payload: Option<i64>,
}

macro_rules! native_apply_case {
    ($source:expr, $ok:expr, $payload:expr $(, test_title = $title:expr)?) => {
        NativeApplyCase {
            test_title: None $(.or(Some($title.to_string())))?,
            source: $source,
            expect_ok: $ok,
            expected_payload: $payload,
        }
    };
}

#[test]
fn native_clone_and_apply_semantics() {
    let test_data: Vec<_> = vec![
        native_apply_case!(
            || Box::new(Native::new(99i64)),
            true,
            Some(99),
            test_title = "apply from another Native replaces the payload"
        ),
        native_apply_case!(
            || Box::new(5i64),
            false,
            None,
            test_title = "apply from a non-Native type is ShapeMismatch, not a panic"
        ),
    ];

    let mut report = TestReport::new(
        "native_clone_and_apply_semantics",
        "Adapter suite for `src/adapters/unknown.rs`: Native clone shares the Arc; apply replaces only from Native",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let mut native = Native::new(1i64);

        // clone is a cheap Arc clone: same payload allocation, still Unknown
        let cloned = native.reflect_clone();
        let cloned_native = cloned
            .as_ref()
            .reflect_as_any()
            .downcast_ref::<Native>()
            .expect("clone is a Native");
        if !native.ptr_eq(cloned_native) {
            report.fail_case("clone did not share the payload Arc");
        }
        if kind_of(cloned.as_ref()) != ReflectKind::Unknown {
            report.fail_case("clone kind is not Unknown");
        }

        let result = native.reflect_apply((case.source)().as_ref());
        if case.expect_ok {
            match result {
                Ok(()) => {
                    if native.downcast_ref::<i64>() != case.expected_payload.as_ref() {
                        report.fail_case(format!(
                            "payload: expected {:?}, got {:?}",
                            case.expected_payload,
                            native.downcast_ref::<i64>()
                        ));
                    }
                }
                Err(err) => report.fail_case(format!("apply failed unexpectedly: {err}")),
            }
        } else if result.is_ok() {
            report.fail_case("apply unexpectedly succeeded");
        }
    }
    report.finish();
}

#[test]
fn native_sits_inside_reflected_maps() {
    let test_data: Vec<_> = vec![native_case!(
        || Native::new(42i64),
        "i64",
        |n| n.downcast_ref::<i64>() == Some(&42),
        test_title = "Native as a HashMap<String, Box<dyn Reflect>> value"
    )];

    let mut report = TestReport::new(
        "native_sits_inside_reflected_maps",
        "Adapter suite for `src/adapters/unknown.rs`: Native participates inside reflected containers",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let native = (case.make)();
        let key = String::from("fn");
        let mut map: HashMap<String, Box<dyn Reflect>> = HashMap::new();
        map.insert(key.clone(), Box::new(native));
        let reflected: &dyn Reflect = &map;
        if kind_of(reflected) != ReflectKind::Map {
            report.fail_case(format!("kind: expected Map, got {:?}", kind_of(reflected)));
        }
        let value = as_map(reflected)
            .and_then(|m| m.reflect_get(&key))
            .expect("key present");
        if kind_of(value) != ReflectKind::Unknown {
            report.fail_case(format!(
                "value kind: expected Unknown, got {:?}",
                kind_of(value)
            ));
        }
        let payload = value
            .reflect_as_any()
            .downcast_ref::<Native>()
            .and_then(|n| n.downcast_ref::<i64>());
        if payload != Some(&42) {
            report.fail_case(format!("payload: expected Some(42), got {payload:?}"));
        }
    }
    report.finish();
}
