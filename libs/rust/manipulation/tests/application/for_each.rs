//! Application suite for `src/application/for_each.rs`: callback per value
//! found at a JSONPath, incl. early stop.

use std::cell::RefCell;

use crate::common::*;
use dyn_rt_jsonpath::{RegexPathTokenizer, parse_path};
use dyn_rt_manipulation::{are_equal, for_each};
use dyn_rt_reflect::Reflect;
use dyn_rt_test_support::{TestReport, new_test_title};
use serde_json::json;

struct ForEachCase {
    test_title: Option<String>,
    root: Box<dyn Reflect>,
    path: &'static str,
    /// expected visited values, compared with `are_equal` (deep comparison)
    expected_visited: Vec<Box<dyn Reflect>>,
    /// when set, the callback returns false after this many visits (early stop)
    stop_after: Option<usize>,
}

macro_rules! for_each_case {
    ($root:expr, $path:expr, [$($expected:expr),*] $(, stop_after = $stop:expr)? $(, test_title = $title:expr)?) => {
        ForEachCase {
            test_title: None $(.or(Some($title.to_string())))?,
            root: Box::new($root),
            path: $path,
            expected_visited: vec![$(Box::new($expected) as Box<dyn Reflect>),*],
            stop_after: None $(.or(Some($stop)))?,
        }
    };
}

/// Identity helper kept so case entries read uniformly (`rv(...)` = "result
/// value"); the macro boxes the expression.
fn rv<T>(value: T) -> T {
    value
}

#[test]
fn for_each_cases() {
    let test_data: Vec<ForEachCase> = vec![
        for_each_case!(
            json!({
                "one": [1, 2],
                "two": 3,
            }),
            "$[*]",
            [rv(json!([1, 2])), rv(json!(3))],
            test_title = "for_each visits every wildcard match"
        ),
        for_each_case!(
            json!([10, 20, 30]),
            "$[0,-1]",
            [rv(json!(10)), rv(json!(30))],
            test_title = "for_each over union with negative index member"
        ),
        for_each_case!(
            json!({
                "items": [
                    { "Name": "a" },
                    { "Other": "x" },
                    { "Name": "b" },
                ]
            }),
            "$..Name",
            [rv(json!("a")), rv(json!("b"))],
            test_title = "for_each over recursive descent collects all matches"
        ),
        for_each_case!(
            json!([1, 2, 3]),
            "$[*]",
            [rv(json!(1))],
            stop_after = 1,
            test_title = "callback returning false stops iteration early"
        ),
        for_each_case!(
            json!({ "a": 1 }),
            "$.missing",
            [],
            test_title = "for_each over a non-matching path visits nothing"
        ),
        // native built-ins: recursive descent over a Vec of structs
        for_each_case!(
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
            test_title = "for_each recursive descent over native Vec<ComplexDataItem>"
        ),
        // native built-ins: wildcard over a HashMap's values
        for_each_case!(
            {
                let mut m = std::collections::HashMap::new();
                m.insert("a".to_string(), 1i64);
                m
            },
            "$.*",
            [1i64],
            test_title = "for_each wildcard over a native HashMap"
        ),
    ];

    let mut report = TestReport::new(
        "for_each_cases",
        "for_each over reflected data at a JSONPath (src/application/for_each.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let segments = parse_path(&RegexPathTokenizer, case.path);
        let visited: RefCell<Vec<Box<dyn Reflect>>> = RefCell::new(Vec::new());
        let stop_after = case.stop_after;
        let result = for_each(&*case.root, &segments, &mut |value| {
            visited.borrow_mut().push(value.reflect_clone());
            match stop_after {
                Some(limit) => visited.borrow().len() < limit,
                None => true,
            }
        });
        match result {
            Ok(()) => {
                let visited = visited.borrow();
                let mut mismatch = None;
                if visited.len() != case.expected_visited.len() {
                    mismatch = Some(format!(
                        "visited count: expected {}, got {}",
                        case.expected_visited.len(),
                        visited.len()
                    ));
                } else {
                    for (index, (expected, got)) in
                        case.expected_visited.iter().zip(visited.iter()).enumerate()
                    {
                        if !are_equal(&**expected, &**got) {
                            mismatch = Some(format!(
                                "visited {index}: expected {}, got {}",
                                render(&**expected),
                                render(&**got)
                            ));
                            break;
                        }
                    }
                }
                if let Some(detail) = mismatch {
                    report.fail_case(format!("path {} || {}", case.path, detail));
                }
            }
            Err(err) => report.fail_case(format!("unexpected error: {err}")),
        }
    }
    report.finish();
}
