//! Data-driven suite for src/application/kernel/registry.rs (ADR 0004/0009):
//! FnRegistry register/call/remove/merge + FnContext CRUD/reset/shared store.

use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};
use dyn_rt_rust_fn_kernel::error::RustFnError;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{err_kind, registry_with_basics};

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
                let registry = registry_with_basics();
                let args = entity_map! { "a" => box_reflect(2i64), "b" => box_reflect(3i64) };
                let ctx = FnContext::new();
                let result = registry.call("add", &args, &ctx).unwrap();
                format!(
                    "{:?}|{}",
                    result.reflect_scalar_i64(),
                    registry.names().join(",")
                )
            },
            "Some(5)|add,double",
            test_title = "register + call with native args returns native i64 result"
        ),
        case!(
            || {
                let registry = registry_with_basics();
                let outcome = registry.call("nope", &EntityMap::new(), &FnContext::new());
                match outcome {
                    Err(err) => format!("{}|{}", err_kind(&err), err),
                    Ok(_) => "ok".to_string(),
                }
            },
            "UnknownFn|unknown fn: nope",
            test_title = "calling an unknown fn -> UnknownFn"
        ),
        case!(
            || {
                let registry = registry_with_basics();
                let removed = registry.remove("double");
                let other = FnRegistry::new();
                other.register("mul", |args: &EntityMap, _ctx: &FnContext| {
                    let a = args
                        .get("a")
                        .and_then(|v| v.reflect_scalar_i64())
                        .unwrap_or(0);
                    let b = args
                        .get("b")
                        .and_then(|v| v.reflect_scalar_i64())
                        .unwrap_or(0);
                    Ok(box_reflect(a * b))
                });
                let merged = registry.merge(&other);
                format!("{}|{}|{}", removed, merged, registry.names().join(","))
            },
            "true|1|add,mul",
            test_title = "remove + merge (other wins on clashes, count returned)"
        ),
        case!(
            || {
                let ctx = FnContext::new();
                ctx.set("answer", box_reflect(42i64));
                ctx.set("name", box_reflect("dynrt".to_string()));
                let shared = ctx.clone();
                shared.set("extra", box_reflect(true));
                let keys = ctx.keys().join(",");
                let got = ctx.get("answer").and_then(|v| v.reflect_scalar_i64());
                let del = ctx.delete("name");
                let after = ctx.keys().join(",");
                format!("{keys}|{:?}|{}|{after}|{}", got, del, ctx.len())
            },
            "answer,extra,name|Some(42)|true|answer,extra|2",
            test_title = "FnContext CRUD; clones share the same store"
        ),
        case!(
            || {
                let ctx = FnContext::new();
                ctx.set("a", box_reflect(1i64));
                ctx.reset();
                format!("{}|{}", ctx.is_empty(), ctx.keys().len())
            },
            "true|0",
            test_title = "reset clears the whole context"
        ),
        case!(
            || {
                // fns receive ctx read-write: a fn that stores into ctx
                let registry = FnRegistry::new();
                registry.register("stash", |_args: &EntityMap, ctx: &FnContext| {
                    ctx.set("stashed", box_reflect("yes".to_string()));
                    Ok(box_reflect("ok".to_string()))
                });
                let ctx = FnContext::new();
                let _ = registry.call("stash", &EntityMap::new(), &ctx).unwrap();
                format!(
                    "{:?}",
                    ctx.get("stashed").and_then(|v| v.reflect_scalar_string())
                )
            },
            "Some(\"yes\")",
            test_title = "registered fns can write to the shared ctx (read-write)"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_registry_cases",
        "rust-fn-kernel application: FnRegistry + FnContext (src/application/kernel/registry.rs)",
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

// silence unused-import warning for RustFnError in some feature combos
#[allow(unused)]
fn _marker(_: &RustFnError) {}
