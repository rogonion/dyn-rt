//! Adapter suite for `src/adapters/entity.rs`: EntityMap ordering, replace, accessors.

use dyn_rt_reflect::{box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// What one entity probe observes.
struct EntityProbe {
    keys: Vec<String>,
    a_str: Option<String>,
    b_num: Option<i64>,
    len: usize,
}

struct EntityCase {
    test_title: Option<String>,
    run: fn() -> EntityProbe,
}

macro_rules! entity_case {
    ($run:expr $(, test_title = $title:expr)?) => {
        EntityCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
        }
    };
}

#[test]
fn entity_map_cases() {
    let test_data: Vec<_> = vec![
        entity_case!(
            || {
                let mut m = entity_map! {
                    "b" => 2i64,
                    "a" => "x".to_string(),
                    "c" => true,
                };
                // duplicate key replaces in place, order preserved
                m.insert("a", box_reflect("y".to_string()));
                EntityProbe {
                    keys: m.iter().map(|(k, _)| k.to_string()).collect(),
                    a_str: m.get_str("a").map(|s| s.to_string()),
                    b_num: m.get_i64("b"),
                    len: m.len(),
                }
            },
            test_title = "insertion order kept, duplicate key replaces in place"
        ),
        entity_case!(
            || {
                let mut m = entity_map! { "n" => 7i64 };
                let removed = m.remove("n").is_some();
                let after = m.get("n").is_some();
                EntityProbe {
                    keys: vec![],
                    a_str: None,
                    b_num: None,
                    len: if removed && !after { 0 } else { 99 },
                }
            },
            test_title = "remove takes the value out"
        ),
    ];

    let mut report = TestReport::new(
        "entity_map_cases",
        "Adapter suite for `src/adapters/entity.rs`: EntityMap ordering, replace, accessors",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        if title.as_str().contains("insertion order") {
            if probe.keys != vec!["b", "a", "c"] {
                report.fail_case(format!("keys: expected [b, a, c], got {:?}", probe.keys));
            }
            if probe.a_str.as_deref() != Some("y") {
                report.fail_case(format!(
                    "get_str(a): expected Some(y), got {:?}",
                    probe.a_str
                ));
            }
            if probe.b_num != Some(2) {
                report.fail_case(format!(
                    "get_i64(b): expected Some(2), got {:?}",
                    probe.b_num
                ));
            }
            if probe.len != 3 {
                report.fail_case(format!("len: expected 3, got {}", probe.len));
            }
        } else if title.as_str().contains("remove") {
            if probe.len != 0 {
                report.fail_case(format!(
                    "expected removal to succeed, len marker {}",
                    probe.len
                ));
            }
        } else {
            report.fail_case("unknown case".to_string());
        }
    }
    report.finish();
}
