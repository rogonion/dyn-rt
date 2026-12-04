//! Data-driven suite for src/application/delete.rs (ADR 0004/0009): cases
//! ported from go-json's object/delete_test.go.

use crate::common::*;
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_manipulation::application::{are_equal, delete};
use dyn_rt_reflect::Reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use serde_json::{Value, json};

struct DeleteCase {
    test_title: Option<String>,
    root: Box<dyn Reflect>,
    path: &'static str,
    expected_count: usize,
    /// expected root after the delete, compared with `are_equal` (deep
    /// comparison, like go's tests)
    expected_root: Box<dyn Reflect>,
    /// how to render the root for failure messages (Value/scalar default)
    render_root: fn(&dyn Reflect) -> String,
    expect_error: Option<&'static str>,
}

macro_rules! delete_case {
    ($root:expr, $path:expr, $count:expr, $expected_root:expr $(, expect_error = $err:expr)? $(, render = $render:expr)? $(, test_title = $title:expr)?) => {
        DeleteCase {
            test_title: None $(.or(Some($title.to_string())))?,
            root: Box::new($root),
            path: $path,
            expected_count: $count,
            expected_root: Box::new($expected_root) as Box<dyn Reflect>,
            render_root: {
                let r: Option<fn(&dyn Reflect) -> String> = None $(.or(Some($render)))?;
                r.unwrap_or(render)
            },
            expect_error: None $(.or(Some($err)))?,
        }
    };
}

/// Identity helper kept so case entries read uniformly (`rv(...)` = "result
/// value"); the macro boxes the expression.
fn rv<T>(value: T) -> T {
    value
}

#[test]
fn delete_cases() {
    let test_data: Vec<DeleteCase> = vec![
        // delete a map entry
        delete_case!(
            json!({ "address": { "address": "test" } }),
            "$.address",
            1,
            rv(json!({})),
            test_title = "delete map entry (go $.address)"
        ),
        // delete non-existent map key: no-op, count 0
        delete_case!(
            json!({ "a": 1 }),
            "$.b",
            0,
            rv(json!({ "a": 1 })),
            test_title = "delete non-existent map key is a no-op (go)"
        ),
        // delete a sequence element (shift left)
        delete_case!(
            json!([1, 2, 3, 4]),
            "$[1]",
            1,
            rv(json!([1, 3, 4])),
            test_title = "delete slice element shifts left (go $[1])"
        ),
        // delete index out of bounds
        delete_case!(
            json!([1, 2]),
            "$[5]",
            0,
            rv(json!([1, 2])),
            expect_error = "out of range",
            test_title = "delete index out of bounds errors (go)"
        ),
        // delete a struct field resets it to zero
        delete_case!(
            ComplexData {
                user: User {
                    id: 10,
                    name: "amy".to_string(),
                    email: "a@b.c".to_string()
                },
                ..Default::default()
            },
            "$.User.Name",
            1,
            ComplexData {
                user: User {
                    id: 10,
                    name: String::new(),
                    email: "a@b.c".to_string()
                },
                ..Default::default()
            },
            render = render_debug::<ComplexData>,
            test_title = "delete struct field resets it to zero (go)"
        ),
        // union delete on struct fields
        delete_case!(
            ComplexData {
                user: User {
                    id: 10,
                    name: "amy".to_string(),
                    email: "a@b.c".to_string()
                },
                ..Default::default()
            },
            "$.User['Name','Email']",
            2,
            ComplexData {
                user: User {
                    id: 10,
                    ..Default::default()
                },
                ..Default::default()
            },
            render = render_debug::<ComplexData>,
            test_title = "union delete on struct fields (go)"
        ),
        // recursive descent delete
        delete_case!(
            json!([
                { "User": { "Name": "Alice" } },
                { "Items": [ { "Name": "Item 1" } ] },
            ]),
            "$..Name",
            2,
            rv(json!([
                { "User": {} },
                { "Items": [ {} ] },
            ])),
            test_title = "recursive descent delete removes every Name (go $..Name)"
        ),
        // slice selector delete
        delete_case!(
            json!([1, 2, 3, 4]),
            "$[::2]",
            2,
            rv(json!([2, 4])),
            test_title = "slice selector deletes every second element (go $[::2])"
        ),
        // root delete resets the source to its zero value
        delete_case!(
            json!({ "a": 1 }),
            "$",
            1,
            rv(json!(null)),
            test_title = "delete root resets source to zero (go Delete root object)"
        ),
        // key on a primitive errors
        delete_case!(
            json!(123),
            "$.key",
            0,
            rv(json!(123)),
            expect_error = "unsupported",
            test_title = "delete property from primitive errors (go)"
        ),
        // union with a negative index member deletes first and last
        delete_case!(
            json!([1, 2, 3]),
            "$[0,-1]",
            2,
            rv(json!([2])),
            test_title = "union delete with negative index member removes first and last"
        ),
        // union with a slice member deletes the expanded indices
        delete_case!(
            json!((0..5).map(|i| json!(i as i64)).collect::<Vec<Value>>()),
            "$[1, 2:4]",
            3,
            rv(json!([0, 4])),
            test_title = "union delete with slice member removes the expanded indices"
        ),
        // --- native built-in types (not Value) -----------------------------
        delete_case!(
            {
                let mut m = std::collections::BTreeMap::new();
                m.insert("a".to_string(), 1i64);
                m.insert("b".to_string(), 2i64);
                m
            },
            "$.a",
            1,
            {
                let mut m = std::collections::BTreeMap::new();
                m.insert("b".to_string(), 2i64);
                m
            },
            render = render_debug::<std::collections::BTreeMap<String, i64>>,
            test_title = "native BTreeMap<String, i64> entry delete"
        ),
        delete_case!(
            vec![
                User {
                    id: 1,
                    name: "Ann".to_string(),
                    email: "a@x".to_string()
                },
                User {
                    id: 2,
                    name: "Bob".to_string(),
                    email: "b@x".to_string()
                },
            ],
            "$[0]",
            1,
            vec![User {
                id: 2,
                name: "Bob".to_string(),
                email: "b@x".to_string()
            },],
            render = render_debug::<Vec<User>>,
            test_title = "native Vec<User> element delete shifts left"
        ),
        delete_case!(
            (1i64, "x".to_string(), true),
            "$.0",
            1,
            (0i64, "x".to_string(), true),
            render = render_debug::<(i64, String, bool)>,
            test_title = "tuple field delete resets it to zero"
        ),
        delete_case!(
            [10i64, 20, 30],
            "$[0]",
            0,
            [10i64, 20, 30],
            expect_error = "unsupported",
            render = render_debug::<[i64; 3]>,
            test_title = "delete on a fixed-size array errors (size cannot change)"
        ),
    ];

    let mut report = TestReport::new(
        "delete_cases",
        "delete at a JSONPath (src/application/delete.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let mut root = case.root.reflect_clone();
        let segments = parse_path(&RegexPathTokenizer, case.path);
        let result = delete(&mut *root, &segments);
        match (&case.expect_error, result) {
            (Some(fragment), Err(err)) => {
                if !err.to_string().contains(fragment) {
                    report.fail_case(format!("expected error containing {fragment:?}, got {err}"));
                }
            }
            (Some(fragment), Ok(count)) => {
                report.fail_case(format!(
                    "expected error containing {fragment:?}, got Ok({count})"
                ));
            }
            (None, Err(err)) => {
                report.fail_case(format!("unexpected error: {err}"));
            }
            (None, Ok(count)) => {
                if count != case.expected_count {
                    report.fail_case(format!(
                        "path {} || expected count {}, got {}",
                        case.path, case.expected_count, count
                    ));
                }
                if !are_equal(&*case.expected_root, &*root) {
                    report.fail_case(format!(
                        "path {} || expected root {}, got {}",
                        case.path,
                        (case.render_root)(&*case.expected_root),
                        (case.render_root)(&*root)
                    ));
                }
            }
        }
    }
    report.finish();
}
