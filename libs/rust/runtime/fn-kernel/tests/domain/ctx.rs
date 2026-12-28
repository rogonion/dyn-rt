//! Data-driven suite for src/domain/ctx.rs (ADR 0004/0009): FnContext
//! CRUD/reset/shared store — the same methods back the ctx directives and the
//! in-program surface.

use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, register_fn};
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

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
async fn ctx_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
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
                }
            },
            "answer,extra,name|Some(42)|true|answer,extra|2",
            test_title = "FnContext CRUD; clones share the same store"
        ),
        case!(
            async {
                {
                    let ctx = FnContext::new();
                    ctx.set("a", box_reflect(1i64));
                    ctx.reset();
                    format!("{}|{}", ctx.is_empty(), ctx.keys().len())
                }
            },
            "true|0",
            test_title = "reset clears the whole context"
        ),
        case!(
            async {
                {
                    // fns receive ctx read-write: a fn that stores into ctx
                    let registry = DefaultFnRegistry::new();
                    register_fn(&registry, "stash", |_args: &EntityMap, ctx: &FnContext| {
                        ctx.set("stashed", box_reflect("yes".to_string()));
                        Ok(box_reflect("ok".to_string()))
                    });
                    let ctx = FnContext::new();
                    let _ = registry.call("stash", &EntityMap::new(), &ctx).unwrap();
                    format!(
                        "{:?}",
                        ctx.get("stashed").and_then(|v| v.reflect_scalar_string())
                    )
                }
            },
            "Some(\"yes\")",
            test_title = "registered fns can write to the shared ctx (read-write)"
        ),
    ];
    let mut report = TestReport::new(
        "fn_ctx_cases",
        "fn-kernel domain: FnContext CRUD/reset/shared store (src/domain/ctx.rs)",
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
