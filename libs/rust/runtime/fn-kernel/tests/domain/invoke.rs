//! Data-driven suite for src/domain/invoke.rs (ADR 0004/0009):
//! directive discovery, op paths, invoke payload parsing, argument resolution
//! (value + invocation), to_native.

use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
use dyn_rt_fn_kernel::domain::ctx::FnContext;
use dyn_rt_fn_kernel::domain::invoke::{
    ctx_op, find_our_directive, is_invoke_path, op_path, parse_invoke, parse_snippet,
    resolve_invoke, to_native,
};
use dyn_rt_md_directive::application::extract;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{cell, err_kind, invoke_cell_add, invoke_cell_nested, registry_with_basics};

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
async fn invoke_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let set = extract(&invoke_cell_add()).unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let path = op_path(d).unwrap();
                    format!("{}|{}", path, is_invoke_path(&path))
                }
            },
            "/invoke|true",
            test_title = "find_our_directive + op_path + is_invoke_path on an invoke cell"
        ),
        case!(
            async {
                {
                    let set = extract(&cell(
                        "dynrt://fn-kernel/ctx/set",
                        "key = \"k\"\nvalue = 1\n",
                    ))
                    .unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let path = op_path(d).unwrap();
                    format!("{}|{:?}", path, ctx_op(&path))
                }
            },
            "/ctx/set|Some(\"set\")",
            test_title = "ctx op path recognition (ctx_op)"
        ),
        case!(
            async {
                {
                    let set = extract(&cell("dynrt://fn-kernel/ctx/bogus", "")).unwrap();
                    let d = find_our_directive(&set).unwrap();
                    format!("{:?}", ctx_op(&op_path(d).unwrap()))
                }
            },
            "None",
            test_title = "unknown ctx op -> None"
        ),
        case!(
            async {
                {
                    let set = extract(&invoke_cell_add()).unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let spec = parse_invoke(d).unwrap();
                    format!(
                        "{}|{}",
                        spec.fn_name,
                        spec.arguments.reflect_stable_string().contains("arguments")
                            || spec.arguments.reflect_stable_string().contains("a")
                    )
                }
            },
            "add|true",
            test_title = "parse_invoke reads fn_name + arguments table"
        ),
        case!(
            async {
                {
                    let set = extract(&invoke_cell_add()).unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let spec = parse_invoke(d).unwrap();
                    let registry = registry_with_basics();
                    let ctx = FnContext::new();
                    let (name, args) = resolve_invoke(&spec, &registry, &ctx).unwrap();
                    let a = args.get("a").and_then(|v| v.reflect_scalar_i64());
                    let b = args.get("b").and_then(|v| v.reflect_scalar_i64());
                    format!("{name}|{:?}|{:?}", a, b)
                }
            },
            "add|Some(20)|Some(22)",
            test_title = "resolve_invoke: value args become native i64"
        ),
        case!(
            async {
                {
                    let set = extract(&invoke_cell_nested()).unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let spec = parse_invoke(d).unwrap();
                    let registry = registry_with_basics();
                    let ctx = FnContext::new();
                    let (name, args) = resolve_invoke(&spec, &registry, &ctx).unwrap();
                    let b = args.get("b").and_then(|v| v.reflect_scalar_i64());
                    format!("{name}|{:?}", b)
                }
            },
            "add|Some(42)",
            test_title = "resolve_invoke: invocation arg calls the nested fn (double(21)=42)"
        ),
        case!(
            async {
                {
                    let set = extract(&cell(
                        "dynrt://fn-kernel/invoke",
                        "fn_name = \"add\"\n\n[arguments.a]\ntype = \"magic\"\nvalue = 1\n",
                    ))
                    .unwrap();
                    let d = find_our_directive(&set).unwrap();
                    let spec = parse_invoke(d).unwrap();
                    let outcome =
                        resolve_invoke(&spec, &DefaultFnRegistry::new(), &FnContext::new());
                    match outcome {
                        Err(err) => format!("{}|{}", err_kind(&err), err),
                        Ok(_) => "ok".to_string(),
                    }
                }
            },
            "ArgError|argument error: argument 'a' has unknown type 'magic' (expected value|invocation)",
            test_title = "unknown arg type -> ArgError"
        ),
        case!(
            async {
                {
                    let tree = parse_snippet("toml", "x = 1\n").unwrap();
                    let native = to_native(&*tree);
                    let map = dyn_rt_reflect::as_map(&*native).unwrap();
                    let x = map
                        .reflect_get(&dyn_rt_reflect::box_reflect("x".to_string()))
                        .unwrap();
                    format!("{:?}", x.reflect_scalar_i64())
                }
            },
            "Some(1)",
            test_title = "to_native normalizes snippet trees to native types (i64 not string)"
        ),
    ];
    let mut report = TestReport::new(
        "rust_fn_invoke_cases",
        "fn-kernel application: directive discovery + invoke parsing/resolution (src/application/kernel/invoke.rs)",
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
