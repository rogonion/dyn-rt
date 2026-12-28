//! Data-driven suite for src/adapters/registry.rs (ADR 0004/0009):
//! DefaultFnRegistry register/call/remove/merge over the FnRegistry port.

use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_fn_kernel::error::FnKernelError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{err_kind, registry_with_basics};

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

#[tokio::test]
async fn registry_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let registry = registry_with_basics();
                    let args = entity_map! { "a" => box_reflect(2i64), "b" => box_reflect(3i64) };
                    let ctx = FnContext::new();
                    let result = registry.call("add", &args, &ctx).unwrap();
                    format!(
                        "{:?}|{}",
                        result.reflect_scalar_i64(),
                        registry.names().join(",")
                    )
                }
            },
            "Some(5)|add,double",
            test_title = "register + call with native args returns native i64 result"
        ),
        case!(
            async {
                {
                    let registry = registry_with_basics();
                    let outcome = registry.call("nope", &EntityMap::new(), &FnContext::new());
                    match outcome {
                        Err(err) => format!("{}|{}", err_kind(&err), err),
                        Ok(_) => "ok".to_string(),
                    }
                }
            },
            "UnknownFn|unknown fn: nope",
            test_title = "calling an unknown fn -> UnknownFn"
        ),
        case!(
            async {
                {
                    let registry = registry_with_basics();
                    let removed = registry.remove("double");
                    let other = DefaultFnRegistry::new();
                    register_fn(&other, "mul", |args: &EntityMap, _ctx: &FnContext| {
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
                }
            },
            "true|1|add,mul",
            test_title = "remove + merge (other wins on clashes, count returned)"
        ),
    ];
    let mut report = TestReport::new(
        "fn_registry_cases",
        "fn-kernel adapters: DefaultFnRegistry register/call/remove/merge over the FnRegistry port (src/adapters/registry.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}

// silence unused-import warning for FnKernelError in some feature combos
#[allow(unused)]
fn _marker(_: &FnKernelError) {}
