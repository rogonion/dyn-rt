//! Data-driven suite for the metadatamodel `groupindex` subdomain's stable
//! string rendering (ADR 0004/0009): src/groupindex/domain.rs —
//! `render_stable_string` over every reflect shape (scalars, sequences,
//! maps, STRUCTS, enums, indirections) and `Signature::generate_signature`
//! over rows of boxed reflected cells.

use std::any::type_name;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use dyn_rt_metadatamodel::groupindex::{Signature, render_stable_string};
use dyn_rt_reflect::adapters::built_in::unknown::native::Native;
use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectStruct, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};
use serde_json::json;

#[derive(ReflectStruct, Clone, Debug, PartialEq)]
struct Point {
    #[reflect(rename = "X")]
    x: i64,
    #[reflect(rename = "Y")]
    y: i64,
}

#[derive(ReflectEnum, Clone, Debug, PartialEq)]
enum Shape {
    Dot(Point),
    Empty,
}

struct RenderCase {
    test_title: Option<String>,
    value: Box<dyn Reflect>,
    expected: String,
}

macro_rules! render_case {
    ($value:expr, $expected:expr $(, test_title = $title:expr)?) => {
        RenderCase {
            test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            expected: $expected.to_string(),
        }
    };
}

#[test]
fn render_stable_string_cases() {
    let test_data: Vec<_> = vec![
        render_case!(
            box_reflect(42i64),
            "42",
            test_title = "i64 scalar renders bare"
        ),
        render_case!(
            box_reflect(1.5f64),
            "1.5",
            test_title = "f64 scalar renders via to_string"
        ),
        render_case!(box_reflect(true), "true", test_title = "bool scalar"),
        render_case!(
            box_reflect("Alice".to_string()),
            "Alice",
            test_title = "String renders as-is (unquoted)"
        ),
        render_case!(
            box_reflect(vec![1i64, 2i64]),
            "[1|2]",
            test_title = "sequence renders [a|b]"
        ),
        render_case!(
            box_reflect(Box::new(7i64)),
            "7",
            test_title = "Box indirection unwraps recursively"
        ),
        render_case!(
            box_reflect(Some("hi".to_string())),
            "hi",
            test_title = "Option::Some payload unwraps"
        ),
        render_case!(
            box_reflect(Option::<i64>::None),
            "None",
            test_title = "Option::None renders as the variant name"
        ),
        render_case!(
            box_reflect(Point { x: 1, y: 2 }),
            "groupindex::Point#{X:1,Y:2}",
            test_title = "struct renders TypeName#{field:v,...} in declaration order"
        ),
        render_case!(
            box_reflect(Shape::Dot(Point { x: 3, y: 4 })),
            "Dot(groupindex::Point#{X:3,Y:4})",
            test_title = "enum renders Variant(payload), recursing into the payload"
        ),
        render_case!(
            box_reflect(Shape::Empty),
            "Empty",
            test_title = "unit enum variant renders bare"
        ),
        render_case!(
            box_reflect({
                let mut map = BTreeMap::new();
                map.insert("a".to_string(), 1i64);
                map.insert("b".to_string(), 2i64);
                map
            }),
            "{a:1,b:2}",
            test_title = "BTreeMap renders {k:v} in key order, recursing into values"
        ),
        render_case!(
            box_reflect({
                let mut map = HashMap::new();
                map.insert("k".to_string(), 9i64);
                map
            }),
            "{k:9}",
            test_title = "HashMap renders {k:v}, recursing into keys and values"
        ),
        render_case!(
            box_reflect([1i64, 2, 3]),
            "[1|2|3]",
            test_title = "fixed array renders like a sequence"
        ),
        render_case!(
            box_reflect((1i64, "x".to_string())),
            format!("{}#{{0:1,1:x}}", type_name::<(i64, String)>()),
            test_title = "tuple renders as struct shape with positional field names"
        ),
        render_case!(
            box_reflect(Rc::new(5i64)),
            "5",
            test_title = "Rc indirection unwraps via the inner value's own method"
        ),
        render_case!(
            box_reflect(Arc::new(true)),
            "true",
            test_title = "Arc indirection unwraps via the inner value's own method"
        ),
        render_case!(
            box_reflect(RefCell::new(6i64)),
            "6",
            test_title = "RefCell indirection unwraps via the inner value's own method"
        ),
        render_case!(
            box_reflect(Mutex::new(7i64)),
            "7",
            test_title = "Mutex indirection unwraps via the inner value's own method"
        ),
        render_case!(
            box_reflect(box_reflect(9i64)),
            "9",
            test_title = "Box<dyn Reflect> unwraps to the inner reflected value"
        ),
        render_case!(
            box_reflect(Box::new(vec![1i64, 2i64])),
            "[1|2]",
            test_title = "Box<Vec> unwraps, then recurses into the sequence"
        ),
        render_case!(
            box_reflect(vec![Point { x: 1, y: 2 }, Point { x: 3, y: 4 }]),
            "[groupindex::Point#{X:1,Y:2}|groupindex::Point#{X:3,Y:4}]",
            test_title = "sequence of structs recurses through each struct's own method"
        ),
        render_case!(
            box_reflect({
                let mut map = BTreeMap::new();
                map.insert("p".to_string(), Point { x: 1, y: 2 });
                map
            }),
            "{p:groupindex::Point#{X:1,Y:2}}",
            test_title = "map values recurse through the value's own method"
        ),
        render_case!(
            box_reflect(entity_map! { "a" => 1i64, "b" => "x".to_string() }),
            "{a:1,b:x}",
            test_title = "EntityMap renders as a map in insertion order"
        ),
        render_case!(
            box_reflect(json!({"a": 1, "b": [true, "x"]})),
            "{a:1,b:[true|x]}",
            test_title = "serde_json object/array render structurally (preserve_order)"
        ),
        render_case!(
            box_reflect(json!(null)),
            "null",
            test_title = "serde_json null renders as its type name"
        ),
        render_case!(
            box_reflect(json!(2.5)),
            "2.5",
            test_title = "serde_json number renders via the scalar f64 form"
        ),
        render_case!(
            box_reflect(Native::new(5i64)),
            "i64",
            test_title = "Unknown kind (Native) renders as its type name"
        ),
    ];

    let mut report = TestReport::new(
        "render_stable_string_cases",
        "groupindex render_stable_string over all reflect shapes (src/groupindex/domain.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let got = render_stable_string(case.value.as_ref());
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

/// Builds a row map (column key → cell) for signature cases.
fn row_map(entries: Vec<(&str, Box<dyn Reflect>)>) -> HashMap<String, Box<dyn Reflect>> {
    entries
        .into_iter()
        .map(|(key, cell)| (key.to_string(), cell))
        .collect()
}

struct SignatureCase {
    test_title: Option<String>,
    row: HashMap<String, Box<dyn Reflect>>,
    columns: Vec<String>,
    expected: String,
}

macro_rules! signature_case {
    ($row:expr, $columns:expr, $expected:expr $(, test_title = $title:expr)?) => {
        SignatureCase {
            test_title: None $(.or(Some($title.to_string())))?,
            row: $row,
            columns: $columns,
            expected: $expected.to_string(),
        }
    };
}

#[test]
fn generate_signature_cases() {
    let test_data: Vec<_> = vec![
        signature_case!(
            row_map(vec![
                ("'1.ID'", box_reflect(1i64)),
                ("'1.Name'", box_reflect("Alice".to_string())),
            ]),
            vec!["'1.ID'".to_string()],
            "1",
            test_title = "signature reads the selected column by key and joins with |"
        ),
        signature_case!(
            row_map(vec![
                ("'1.P'", box_reflect(Point { x: 1, y: 2 })),
                ("'1.S'", box_reflect(vec!["a".to_string(), "b".to_string()])),
            ]),
            vec!["'1.P'".to_string(), "'1.S'".to_string()],
            "groupindex::Point#{X:1,Y:2}|[a|b]",
            test_title = "struct and sequence cells render structurally in the signature"
        ),
        signature_case!(
            row_map(vec![("'1.ID'", box_reflect(9i64))]),
            vec![],
            "",
            test_title = "empty column selection yields an empty signature"
        ),
        signature_case!(
            row_map(vec![("'1.ID'", box_reflect(9i64))]),
            vec!["'2.Missing'".to_string()],
            "nil",
            test_title = "a column key absent from the row renders as nil"
        ),
    ];

    let mut report = TestReport::new(
        "generate_signature_cases",
        "Signature::generate_signature over row maps, cells read by key (src/groupindex/domain.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        let signature = Signature::default();
        let got = signature.generate_signature(&case.row, &case.columns);
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {got:?}", case.expected));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}
