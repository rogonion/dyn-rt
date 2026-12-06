//! Adapter suite for `src/adapters/built_in/map/hash_map.rs`: `HashMap<K, V>`
//! as a reflect map (get/set/contains/delete/keys/len, kind, deep clone).

use std::collections::HashMap;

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

fn sample() -> HashMap<String, i64> {
    let mut m = HashMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".to_string(), 2);
    m
}

#[test]
fn hash_map_cases() {
    let test_data: Vec<_> = vec![
        map_case!(
            || {
                let m = sample();
                format!(
                    "{:?}",
                    as_map(&m)
                        .unwrap()
                        .reflect_get(&"a".to_string())
                        .and_then(|v| v.reflect_scalar_i64())
                )
            },
            "Some(1)",
            test_title = "hashmap get existing key"
        ),
        map_case!(
            || format!(
                "{}",
                as_map(&sample())
                    .unwrap()
                    .reflect_contains_key(&"zz".to_string())
            ),
            "false",
            test_title = "hashmap contains missing key"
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
            test_title = "hashmap set new key"
        ),
        map_case!(
            || {
                let mut m = sample();
                let ok = match m.reflect_ref_mut() {
                    ReflectRefMut::Map(mm) => mm.reflect_delete_key(&"a".to_string()).is_ok(),
                    _ => unreachable!(),
                };
                format!("{ok}|{}", m.contains_key("a"))
            },
            "true|false",
            test_title = "hashmap delete key"
        ),
        map_case!(
            || {
                let m = sample();
                let mut keys: Vec<String> = as_map(&m)
                    .unwrap()
                    .reflect_iter_keys()
                    .map(|k| k.reflect_scalar_string().unwrap())
                    .collect();
                keys.sort();
                format!("{:?}|{}", keys, as_map(&m).unwrap().reflect_length())
            },
            r#"["a", "b"]|2"#,
            test_title = "hashmap keys + len (sorted for determinism)"
        ),
        map_case!(
            || format!("{:?}", kind_of(&sample())),
            "Map",
            test_title = "hashmap kind is map"
        ),
        map_case!(
            || {
                // HashMap iteration order is randomized per instance, so
                // compare clones by sorted key->value pairs, not raw rendering
                let render_sorted = |v: &dyn Reflect| {
                    let mut pairs: Vec<String> = as_map(v)
                        .unwrap()
                        .reflect_iter()
                        .map(|(k, val)| {
                            format!(
                                "{}:{}",
                                k.reflect_scalar_string().unwrap(),
                                val.reflect_stable_string()
                            )
                        })
                        .collect();
                    pairs.sort();
                    format!("{{{}}}", pairs.join(","))
                };
                let m = sample();
                let cloned = m.reflect_clone();
                format!("{}", render_sorted(&*cloned) == render_sorted(&m))
            },
            "true",
            test_title = "hashmap clone renders equal (sorted keys: HashMap order is randomized)"
        ),
    ];
    let mut report = TestReport::new(
        "hash_map_cases",
        "Adapter suite for src/adapters/built_in/map/hash_map.rs: HashMap<K, V> map ops",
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
