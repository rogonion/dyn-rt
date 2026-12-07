//! Data-driven suite for src/application/get.rs (ADR 0004/0009): cases ported
//! from go-json's object/get_test.go, expressed over serde_json::Value trees
//! and the shared struct fixtures.

use crate::common::*;
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_manipulation::application::{are_equal, get};
use dyn_rt_reflect::Reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use serde_json::{Value, json};

struct GetCase {
    test_title: Option<String>,
    root: Box<dyn Reflect>,
    path: &'static str,
    /// expected results as reflected values, compared with `are_equal`
    /// (deep comparison, like go's tests) — empty = path matches nothing
    expected_values: Vec<Box<dyn Reflect>>,
    /// when set, get must fail with a message containing this fragment
    expect_error: Option<&'static str>,
}

macro_rules! get_case {
    ($root:expr, $path:expr, [$($expected:expr),*] $(, expect_error = $err:expr)? $(, test_title = $title:expr)?) => {
        GetCase {
            test_title: None $(.or(Some($title.to_string())))?,
            root: Box::new($root),
            path: $path,
            expected_values: vec![$(Box::new($expected) as Box<dyn Reflect>),*],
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
fn get_cases() {
    let test_data: Vec<GetCase> = vec![
        // go case 1: complex nested path with maps and structs
        get_case!(
            json!({ "data": { "metadata": "placeholder" } }),
            "$.data.metadata",
            [rv(json!("placeholder"))],
            test_title = "nested map path"
        ),
        // nested struct field via fixtures (go's anonymous struct case)
        get_case!(
            UserProfile {
                name: "amy".to_string(),
                age: 30,
                address: Address {
                    street: "123 Main St".to_string(),
                    city: "Anytown".to_string(),
                    zip_code: None,
                },
            },
            "$.Address.City",
            ["Anytown".to_string()],
            test_title = "struct field path (go case 1 equivalent)"
        ),
        // go case 2: recursive descent with wildcard-ish key over mixed slice
        get_case!(
            json!([
                { "User": { "Name": "Alice" } },
                { "User": { "Name": "Bob" } },
                { "Items": [ { "Name": "Item 1" }, { "Name": "Item 2" } ] },
            ]),
            "$..Name",
            [
                rv(json!("Alice")),
                rv(json!("Bob")),
                rv(json!("Item 1")),
                rv(json!("Item 2"))
            ],
            test_title = "recursive descent collects all Name fields (go case 2)"
        ),
        // go case 3: union on a struct
        get_case!(
            ComplexData {
                user: User {
                    id: 10,
                    name: "Charlie".to_string(),
                    email: "charlie@example.com".to_string()
                },
                ..Default::default()
            },
            "$.User['ID', 'Name']",
            [10i64, "Charlie".to_string()],
            test_title = "union operator over struct fields (go case 3)"
        ),
        // go case 4: deep path with index and field
        get_case!(
            ComplexData {
                items: vec![
                    ComplexDataItem {
                        name: "First".to_string(),
                        value: 10
                    },
                    ComplexDataItem {
                        name: "Second".to_string(),
                        value: 20
                    },
                    ComplexDataItem {
                        name: "Third".to_string(),
                        value: 30
                    },
                ],
                ..Default::default()
            },
            "$.Items[1].Value",
            [20i64],
            test_title = "slice index then struct field (go case 4)"
        ),
        // go case 5: path that matches nothing
        get_case!(
            json!({ "store": { "book": "fiction" } }),
            "$.store.magazine",
            [],
            test_title = "missing map key yields no results (go case 5)"
        ),
        // go: recursive descent + slice + union
        get_case!(
            json!([
                { "one": { "Three": [0, 1, 2, 3, { "04": [0, 4] }, 5] } },
                { "Two": { "Three": [0, 3, { "TwentyFour": 24 }] } },
            ]),
            "$..Three[::2]['TwentyFour','04']",
            [rv(json!([0, 4])), rv(json!(24))],
            test_title = "recursive descent with slice then union (go case 6 equivalent)"
        ),
        // go: wildcard on map values found via recursive descent (go $.one..Two[*])
        get_case!(
            json!({
                "one": [
                    1,
                    { "Two": [12] },
                    { "three": ["four"] },
                    { "five": [ { "Two": [13] } ] },
                ]
            }),
            "$.one..Two[*]",
            [rv(json!(12)), rv(json!(13))],
            test_title = "descent into key then wildcard over map values (go $.one..Two[*])"
        ),
        // go: index into map-valued slice element by key
        get_case!(
            json!({ "three": [ { "0": 0 }, { "1": 1 } ] }),
            "$.three[1].['1']",
            [rv(json!(1))],
            test_title = "index then bracket key (go $.three[1].['1'])"
        ),
        // go: root
        get_case!(
            json!("root value"),
            "$",
            [rv(json!("root value"))],
            test_title = "get root object (go)"
        ),
        // go: index out of bounds
        get_case!(
            json!([1, 2]),
            "$[5]",
            [],
            expect_error = "out of range",
            test_title = "index out of bounds errors (go)"
        ),
        // go: property from primitive
        get_case!(
            json!(123),
            "$.key",
            [],
            expect_error = "unsupported",
            test_title = "key on primitive errors (go)"
        ),
        // int map keys: an index segment on a map is unsupported (go errors too)
        get_case!(
            {
                let mut m = std::collections::HashMap::new();
                m.insert(7i64, json!("seven"));
                m
            },
            "$[7]",
            [],
            expect_error = "unsupported",
            test_title = "index segment on an int-keyed map errors"
        ),
        // map with int keys addressed by a string key: NO key conversion happens
        // (that is the schema layer's job), so the string key simply doesn't match
        get_case!(
            {
                let mut m = std::collections::HashMap::new();
                m.insert(3i64, json!("three"));
                m
            },
            "$['3']",
            [],
            test_title = "string key on int-keyed map does not match (no key conversion)"
        ),
        // non-numeric key on an int-keyed map: no match and no error either
        get_case!(
            {
                let mut m: std::collections::HashMap<i64, String> =
                    std::collections::HashMap::new();
                m.insert(1i64, "one".to_string());
                m
            },
            "$.not_an_int",
            [],
            test_title = "non-numeric key on int-keyed map: no match, no error (no key conversion)"
        ),
        // slice selector on a sequence
        get_case!(
            json!((0..6).map(|i| json!(i as i64)).collect::<Vec<Value>>()),
            "$[1:5:2]",
            [rv(json!(1)), rv(json!(3))],
            test_title = "slice selector [1:5:2]"
        ),
        // wildcard terminal on a sequence
        get_case!(
            json!([1, 2, 3]),
            "$[*]",
            [rv(json!(1)), rv(json!(2)), rv(json!(3))],
            test_title = "wildcard over sequence"
        ),
        // union of indices
        get_case!(
            json!([10, 20, 30]),
            "$[0,2]",
            [rv(json!(10)), rv(json!(30))],
            test_title = "union of indices"
        ),
        // negative index
        get_case!(
            json!([10, 20, 30]),
            "$[-1]",
            [rv(json!(30))],
            test_title = "negative index counts from the end"
        ),
        // Box indirection unwrapping
        get_case!(
            Box::new(json!({ "a": 1 })),
            "$.a",
            [rv(json!(1))],
            test_title = "boxed map unwraps through indirection"
        ),
        // Option Some unwrapping
        get_case!(
            Some(json!(42)),
            "$",
            [rv(json!(42))],
            test_title = "Some payload is the root value"
        ),
        // union with a negative index member
        get_case!(
            json!([10, 20, 30]),
            "$[0,-1]",
            [rv(json!(10)), rv(json!(30))],
            test_title = "union with negative index member"
        ),
        // union with a slice member
        get_case!(
            json!((0..6).map(|i| json!(i as i64)).collect::<Vec<Value>>()),
            "$[1, 2:4]",
            [rv(json!(1)), rv(json!(2)), rv(json!(3))],
            test_title = "union with a slice member expands the slice"
        ),
        // union with a wildcard member on a map selects all values too
        get_case!(
            json!({ "a": 1, "b": 2 }),
            "$['a', *]",
            [rv(json!(1)), rv(json!(1)), rv(json!(2))],
            test_title = "union of key and wildcard over a map"
        ),
        // --- native built-in types (not Value) -----------------------------
        get_case!(
            {
                let mut m = std::collections::HashMap::new();
                m.insert("a".to_string(), 1i64);
                m.insert("b".to_string(), 2i64);
                m
            },
            "$.a",
            [1i64],
            test_title = "native HashMap<String, i64> key get"
        ),
        get_case!(
            {
                let mut m = std::collections::BTreeMap::new();
                m.insert("b".to_string(), "two".to_string());
                m
            },
            "$.b",
            ["two".to_string()],
            test_title = "native BTreeMap<String, String> key get"
        ),
        get_case!(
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
            "$[1].Name",
            ["Bob".to_string()],
            test_title = "native Vec<User> index then struct field"
        ),
        get_case!(
            {
                let mut m = std::collections::HashMap::new();
                m.insert(
                    "users".to_string(),
                    vec![User {
                        id: 1,
                        name: "Ann".to_string(),
                        email: "a@x".to_string(),
                    }],
                );
                m
            },
            "$.users[0].Name",
            ["Ann".to_string()],
            test_title = "native HashMap<String, Vec<User>> deep path"
        ),
        get_case!(
            UserWithAddress {
                name: "Ann".to_string(),
                address: Box::new(Address {
                    street: "1 Main".to_string(),
                    city: "Nairobi".to_string(),
                    zip_code: Some("00100".to_string()),
                }),
            },
            "$.Address.City",
            ["Nairobi".to_string()],
            test_title = "struct field through a Box<Address> smart pointer"
        ),
        get_case!(
            std::rc::Rc::new(User {
                id: 7,
                name: "RcAnn".to_string(),
                email: "r@x".to_string()
            }),
            "$.Name",
            ["RcAnn".to_string()],
            test_title = "Rc<User> unwraps through indirection"
        ),
        get_case!(
            (1i64, "x".to_string(), true),
            "$.1",
            ["x".to_string()],
            test_title = "tuple positional field get"
        ),
        get_case!(
            [10i64, 20, 30],
            "$[2]",
            [30i64],
            test_title = "fixed-size array [i64; 3] index get"
        ),
        get_case!(
            [10i64, 20, 30],
            "$[-1]",
            [30i64],
            test_title = "fixed-size array negative index get"
        ),
        get_case!(
            vec![
                ComplexDataItem {
                    name: "First".to_string(),
                    value: 1
                },
                ComplexDataItem {
                    name: "Second".to_string(),
                    value: 2
                },
            ],
            "$..Name",
            ["First".to_string(), "Second".to_string()],
            test_title = "recursive descent over native Vec<ComplexDataItem>"
        ),
    ];

    let mut report = TestReport::new(
        "get_cases",
        "get over reflected data at a JSONPath (src/application/get.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let segments = parse_path(&RegexPathTokenizer, case.path);
        let result = get(&*case.root, &segments);
        match (&case.expect_error, result) {
            (Some(fragment), Err(err)) => {
                if !err.to_string().contains(fragment) {
                    report.fail_case(format!("expected error containing {fragment:?}, got {err}"));
                }
            }
            (Some(fragment), Ok(values)) => {
                report.fail_case(format!(
                    "expected error containing {fragment:?}, got {} results",
                    values.len()
                ));
            }
            (None, Err(err)) => {
                report.fail_case(format!("unexpected error: {err}"));
            }
            (None, Ok(values)) => {
                // deep comparison like go's tests (object.AreEqual), with
                // rendered forms only for the failure message
                let mut mismatch = None;
                if values.len() != case.expected_values.len() {
                    mismatch = Some(format!(
                        "result count: expected {}, got {}",
                        case.expected_values.len(),
                        values.len()
                    ));
                } else {
                    for (index, (expected, got)) in
                        case.expected_values.iter().zip(values.iter()).enumerate()
                    {
                        if !are_equal(&**expected, *got) {
                            mismatch = Some(format!(
                                "result {index}: expected {}, got {}",
                                render(&**expected),
                                render(*got)
                            ));
                            break;
                        }
                    }
                }
                if let Some(detail) = mismatch {
                    let rendered: Vec<String> = values.iter().map(|v| render(*v)).collect();
                    report.fail_case(format!(
                        "path {} || {} || all results {:?}",
                        case.path, detail, rendered
                    ));
                }
            }
        }
    }
    report.finish();
}
