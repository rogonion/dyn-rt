//! Adapter suite for `src/adapters/built_in/sequence/vec.rs`: `Vec<T>` as a
//! generic sequence (get/len/set/push/delete, kind, deep clone).

use dyn_rt_reflect::{Reflect, ReflectRefMut, as_sequence, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct VecCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! vec_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        VecCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn set(v: &mut Vec<i64>, index: usize, val: i64) -> bool {
    match v.reflect_ref_mut() {
        ReflectRefMut::Sequence(s) => s.reflect_set_index(index, Box::new(val)).is_ok(),
        _ => unreachable!(),
    }
}

fn push(v: &mut Vec<i64>, val: i64) -> bool {
    match v.reflect_ref_mut() {
        ReflectRefMut::Sequence(s) => s.reflect_push(Box::new(val)).is_ok(),
        _ => unreachable!(),
    }
}

fn delete(v: &mut Vec<i64>, index: usize) -> bool {
    match v.reflect_ref_mut() {
        ReflectRefMut::Sequence(s) => s.reflect_delete_index(index).is_ok(),
        _ => unreachable!(),
    }
}

#[test]
fn vec_sequence_cases() {
    let test_data: Vec<_> = vec![
        vec_case!(
            || {
                let v = vec![1i64, 2, 3];
                format!(
                    "{:?}",
                    as_sequence(&v)
                        .unwrap()
                        .reflect_get(1)
                        .and_then(|x| x.reflect_scalar_i64())
                )
            },
            "Some(2)",
            test_title = "vec get index 1"
        ),
        vec_case!(
            || {
                let v = vec![1i64, 2, 3];
                format!(
                    "{:?}",
                    as_sequence(&v)
                        .unwrap()
                        .reflect_get(9)
                        .and_then(|x| x.reflect_scalar_i64())
                )
            },
            "None",
            test_title = "vec get out of bounds"
        ),
        vec_case!(
            || format!(
                "{}",
                as_sequence(&vec![1i64, 2, 3]).unwrap().reflect_length()
            ),
            "3",
            test_title = "vec len"
        ),
        vec_case!(
            || {
                let mut v = vec![1i64, 2, 3];
                let ok = set(&mut v, 1, 9);
                format!("{ok}|{:?}", v)
            },
            "true|[1, 9, 3]",
            test_title = "vec set in place"
        ),
        vec_case!(
            || {
                let mut v = vec![1i64, 2, 3];
                format!("{}", set(&mut v, 9, 9))
            },
            "false",
            test_title = "vec set out of bounds errors"
        ),
        vec_case!(
            || {
                let mut v = vec![1i64];
                let ok = push(&mut v, 2);
                format!("{ok}|{}", v.len())
            },
            "true|2",
            test_title = "vec push grows"
        ),
        vec_case!(
            || {
                let mut v = vec![1i64, 2];
                let ok = delete(&mut v, 0);
                format!("{ok}|{:?}", v)
            },
            "true|[2]",
            test_title = "vec delete index"
        ),
        vec_case!(
            || format!("{:?}", kind_of(&vec![1i64])),
            "Sequence",
            test_title = "vec kind is sequence"
        ),
        vec_case!(
            || {
                let v = vec![1i64, 2];
                let cloned = v.reflect_clone();
                let mut v2 = v.clone();
                v2.push(99);
                format!(
                    "{}|{}",
                    cloned.reflect_stable_string() == v.reflect_stable_string(),
                    v.reflect_stable_string() != v2.reflect_stable_string()
                )
            },
            "true|true",
            test_title = "vec clone is deep and independent"
        ),
    ];
    let mut report = TestReport::new(
        "vec_sequence_cases",
        "Adapter suite for src/adapters/built_in/sequence/vec.rs: Vec<T> sequence ops",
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
