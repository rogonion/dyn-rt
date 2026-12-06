//! Adapter suite for `src/adapters/built_in/map/btree_map.rs`: `BTreeMap<K, V>`
//! as a reflect map — same ops as hash_map, but keys iterate in sorted order.

use std::collections::BTreeMap;

use dyn_rt_reflect::{Reflect, ReflectRefMut, as_map, kind_of};
use dyn_rt_test_support::{TestReport, new_test_title};

struct MapCase {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! map_case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        MapCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

fn sample() -> BTreeMap<String, i64> {
    let mut m = BTreeMap::new();
    m.insert("b".to_string(), 2);
    m.insert("a".to_string(), 1);
    m
}

#[test]
fn btree_map_cases() {
    let test_data: Vec<_> = vec![
        map_case!(
            || {
                let m = sample();
                format!(
                    "{:?}",
                    as_map(&m)
                        .unwrap()
                        .reflect_get(&"b".to_string())
                        .and_then(|v| v.reflect_scalar_i64())
                )
            },
            "Some(2)",
            test_title = "btree get existing key"
        ),
        map_case!(
            || {
                let m = sample();
                let keys: Vec<String> = as_map(&m)
                    .unwrap()
                    .reflect_iter_keys()
                    .map(|k| k.reflect_scalar_string().unwrap())
                    .collect();
                format!("{:?}", keys)
            },
            r#"["a", "b"]"#,
            test_title = "btree keys iterate in sorted order"
        ),
        map_case!(
            || {
                let mut m = sample();
                let ok = match m.reflect_ref_mut() {
                    ReflectRefMut::Map(mm) => {
                        mm.reflect_set_key(&"c".to_string(), Box::new(3i64)).is_ok()
                    }
                    _ => unreachable!(),
                };
                format!("{ok}|{}", m.len())
            },
            "true|3",
            test_title = "btree set new key"
        ),
        map_case!(
            || format!("{:?}", kind_of(&sample())),
            "Map",
            test_title = "btree kind is map"
        ),
    ];
    let mut report = TestReport::new(
        "btree_map_cases",
        "Adapter suite for src/adapters/built_in/map/btree_map.rs: BTreeMap<K, V> map ops",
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
