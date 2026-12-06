//! Adapter suite for `src/adapters/built_in/indirection/ref_cell.rs`:
//! `RefCell<T>` guarded indirection — borrow-based inner read, clone deep
//! clones the borrowed inner value into a new RefCell.

use std::cell::RefCell;

use dyn_rt_reflect::{Reflect, ReflectIndirection, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct RefCellCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! ref_cell_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        RefCellCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn ref_cell_cases() {
    let test_data: Vec<_> = vec![
        ref_cell_case!(
            || {
                let c = RefCell::new(5i64);
                let mut rendered = String::new();
                c.reflect_get_inner(&mut |result| {
                    if let Ok(inner) = result {
                        rendered = format!("{:?}", inner.reflect_scalar_i64());
                    }
                });
                rendered
            },
            "Some(5)",
            test_title = "RefCell inner read via callback"
        ),
        ref_cell_case!(
            || format!("{:?}", kind_of(&RefCell::new(1i64))),
            "Indirection",
            test_title = "RefCell kind is indirection"
        ),
        ref_cell_case!(
            || {
                let c = RefCell::new(1i64);
                let cloned = c.reflect_clone();
                let cloned_c = cloned
                    .reflect_as_any()
                    .downcast_ref::<RefCell<i64>>()
                    .unwrap();
                *cloned_c.borrow_mut() = 9;
                format!("{}|{}", *c.borrow(), *cloned_c.borrow())
            },
            "1|9",
            test_title = "RefCell clone is a new guard with a cloned inner"
        ),
        ref_cell_case!(
            || {
                let mut c = RefCell::new(1i64);
                format!("{}", c.reflect_delete_inner().is_err())
            },
            "true",
            test_title = "RefCell delete_inner unsupported"
        ),
    ];
    let mut report = TestReport::new(
        "ref_cell_cases",
        "Adapter suite for src/adapters/built_in/indirection/ref_cell.rs: RefCell<T>",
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
