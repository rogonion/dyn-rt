//! Adapter suite for `src/adapters/built_in/indirection/shared_ptr.rs`:
//! `Rc<T>` / `Arc<T>` share the pointer on clone (no deep copy), route as
//! indirections, and allow inner reads.

use std::rc::Rc;
use std::sync::Arc;

use dyn_rt_reflect::{Reflect, kind_of, reflect_with_inner};
use dyn_rt_test_support::{TestReport, new_test_title};

struct PtrCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! ptr_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        PtrCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn shared_ptr_cases() {
    let test_data: Vec<_> = vec![
        ptr_case!(
            || {
                let rc = Rc::new(41i64);
                let cloned = rc.reflect_clone();
                let cloned_rc = cloned.reflect_as_any().downcast_ref::<Rc<i64>>().unwrap();
                format!("{}", Rc::ptr_eq(&rc, cloned_rc))
            },
            "true",
            test_title = "Rc clone shares the pointer"
        ),
        ptr_case!(
            || {
                let arc = Arc::new(7i64);
                let cloned = arc.reflect_clone();
                let cloned_arc = cloned.reflect_as_any().downcast_ref::<Arc<i64>>().unwrap();
                format!("{}", Arc::ptr_eq(&arc, cloned_arc))
            },
            "true",
            test_title = "Arc clone shares the pointer"
        ),
        ptr_case!(
            || format!("{:?}", kind_of(&Rc::new(1i64))),
            "Indirection",
            test_title = "Rc kind is indirection"
        ),
        ptr_case!(
            || {
                let rc = Rc::new("hi".to_string());
                reflect_with_inner(&rc, |inner| {
                    inner.reflect_scalar_string().unwrap_or_default()
                })
                .unwrap_or_default()
            },
            "hi",
            test_title = "Rc inner read reaches the value"
        ),
    ];
    let mut report = TestReport::new(
        "shared_ptr_cases",
        "Adapter suite for src/adapters/built_in/indirection/shared_ptr.rs: Rc/Arc",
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
