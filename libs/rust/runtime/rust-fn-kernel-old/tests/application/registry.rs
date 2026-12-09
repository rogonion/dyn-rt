//! Data-driven suite for src/application/kernel/registry.rs (ADR 0004/0009):
//! the standalone FnRegistry — register / call / remove / merge / names, and
//! Arc-sharing across instances.

use std::sync::Arc;

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::FnRegistry;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::sample_registry;

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let registry = sample_registry();
                let args = entity_map! { "a" => 2i64, "b" => 3i64 };
                let out = registry.call("add", &args).unwrap();
                format!("{}|{:?}", out.reflect_stable_string(), registry.names())
            },
            "5|[\"add\", \"explode\", \"greet\", \"shout\"]",
            test_title = "register + call: add(2,3)=5, names sorted"
        ),
        case!(
            || {
                let registry = sample_registry();
                let replaced = registry.register("add", |_args: &EntityMap| Ok(box_reflect(0i64)));
                let args = entity_map! { "a" => 2i64, "b" => 3i64 };
                format!(
                    "{}|{}",
                    replaced,
                    registry.call("add", &args).unwrap().reflect_stable_string()
                )
            },
            "true|0",
            test_title = "register replaces an existing entry (returns true)"
        ),
        case!(
            || {
                let registry = sample_registry();
                let removed = registry.remove("greet");
                let gone = registry.contains("greet");
                let removed_again = registry.remove("greet");
                format!("{}|{}|{}", removed, gone, removed_again)
            },
            "true|false|false",
            test_title = "remove deletes the entry exactly once"
        ),
        case!(
            || {
                let a = sample_registry();
                let b = FnRegistry::new();
                b.register("extra", |_args: &EntityMap| {
                    Ok(box_reflect("e".to_string()))
                });
                b.register("add", |_args: &EntityMap| Ok(box_reflect(-1i64)));
                let merged = a.merge(&b);
                let args = entity_map! { "a" => 2i64, "b" => 3i64 };
                format!(
                    "{}|{}|{}",
                    merged,
                    a.call("add", &args).unwrap().reflect_stable_string(),
                    a.call("extra", &EntityMap::new())
                        .unwrap()
                        .reflect_stable_string()
                )
            },
            "2|-1|e",
            test_title = "merge folds another registry in (other wins on clashes)"
        ),
        case!(
            || {
                let registry = sample_registry();
                registry
                    .call("nope", &EntityMap::new())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown fn: nope",
            test_title = "call of an unregistered name is UnknownFn"
        ),
        case!(
            || {
                let registry = sample_registry();
                registry
                    .call("explode", &EntityMap::new())
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "fn 'explode' failed: boom",
            test_title = "a failing fn surfaces FnFailed"
        ),
        case!(
            || {
                let shared = sample_registry();
                let k1 = Arc::clone(&shared);
                let k2 = Arc::clone(&shared);
                k1.register("late", |_args: &EntityMap| Ok(box_reflect(1i64)));
                format!("{}", k2.contains("late"))
            },
            "true",
            test_title =
                "Arc-shared registry: a fn registered via one handle is visible via another"
        ),
    ];
    let mut report = TestReport::new(
        "registry_cases",
        "rust-fn-kernel application registry: FnRegistry ops + Arc sharing (src/application/kernel/registry.rs)",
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
