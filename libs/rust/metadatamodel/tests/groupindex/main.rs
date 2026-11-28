//! Data-driven suite for the metadatamodel `groupindex` subdomain's stable
//! string rendering (ADR 0004/0009): src/groupindex/domain.rs —
//! `render_stable_string` over every reflect shape (scalars, sequences,
//! maps, STRUCTS, enums, indirections) and `Signature::generate_signature`
//! over rows of boxed reflected cells.

use dyn_rt_metadatamodel::groupindex::{Signature, render_stable_string};
use dyn_rt_reflect::{Reflect, ReflectEnum, ReflectStruct, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};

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
    expected: &'static str,
}

macro_rules! render_case {
    ($value:expr, $expected:expr $(, test_title = $title:expr)?) => {
        RenderCase {
            test_title: None $(.or(Some($title.to_string())))?,
            value: $value,
            expected: $expected,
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

struct SignatureCase {
    test_title: Option<String>,
    row: Vec<Box<dyn Reflect>>,
    columns: Vec<usize>,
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
            vec![box_reflect(1i64), box_reflect("Alice".to_string())],
            vec![0],
            "1",
            test_title = "signature joins the selected columns with |"
        ),
        signature_case!(
            vec![
                box_reflect(Point { x: 1, y: 2 }),
                box_reflect(vec!["a".to_string(), "b".to_string()])
            ],
            vec![0, 1],
            "groupindex::Point#{X:1,Y:2}|[a|b]",
            test_title = "struct and sequence cells render structurally in the signature"
        ),
        signature_case!(
            vec![box_reflect(9i64)],
            vec![],
            "",
            test_title = "empty column selection yields an empty signature"
        ),
    ];

    let mut report = TestReport::new(
        "generate_signature_cases",
        "Signature::generate_signature over boxed reflected rows (src/groupindex/domain.rs)",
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
