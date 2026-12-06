//! Adapter suite for `src/adapters/built_in/indirection/mutex.rs`:
//! `Mutex<T>` guarded indirection — lock-based inner read, clone deep clones
//! the guarded inner value into a new Mutex.

use std::sync::Mutex;

use dyn_rt_reflect::{Reflect, ReflectIndirection, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct MutexCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! mutex_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        MutexCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn mutex_cases() {
    let test_data: Vec<_> = vec![
        mutex_case!(
            || {
                let m = Mutex::new(5i64);
                let mut rendered = String::new();
                m.reflect_get_inner(&mut |result| {
                    if let Ok(inner) = result {
                        rendered = format!("{:?}", inner.reflect_scalar_i64());
                    }
                });
                rendered
            },
            "Some(5)",
            test_title = "Mutex inner read via callback (locks internally)"
        ),
        mutex_case!(
            || format!("{:?}", kind_of(&Mutex::new(1i64))),
            "Indirection",
            test_title = "Mutex kind is indirection"
        ),
        mutex_case!(
            || {
                let m = Mutex::new(1i64);
                let cloned = m.reflect_clone();
                let cloned_m = cloned
                    .reflect_as_any()
                    .downcast_ref::<Mutex<i64>>()
                    .unwrap();
                *cloned_m.lock().unwrap() = 9;
                format!("{}|{}", *m.lock().unwrap(), *cloned_m.lock().unwrap())
            },
            "1|9",
            test_title = "Mutex clone is a new lock with a cloned inner"
        ),
        mutex_case!(
            || {
                let mut m = Mutex::new(1i64);
                format!("{}", m.reflect_delete_inner().is_err())
            },
            "true",
            test_title = "Mutex delete_inner unsupported"
        ),
    ];
    let mut report = TestReport::new(
        "mutex_cases",
        "Adapter suite for src/adapters/built_in/indirection/mutex.rs: Mutex<T>",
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
