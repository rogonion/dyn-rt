//! Cases for `src/adapters/client/local.rs`: `LocalReferenceExecutor` — the
//! LOCAL door of the executor seam: `fn` references executed as direct
//! in-process `FnRegistry` calls (no frames, no server), against a real
//! `FnKernelBackend`'s registry.

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnHandler, FnRegistry};
use dyn_rt_path::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_path_notebook::adapters::client::local::LocalReferenceExecutor;
use dyn_rt_path_notebook::adapters::server::composed::ComposedPathNotebookRuntime;
use dyn_rt_path_notebook::domain::reference::{
    PathNotebookError, REF_ARGS, REF_CELL, REF_FN, REFERENCE_SCHEME, SCHEME_CELL, SCHEME_FN,
};
use dyn_rt_path_notebook::domain::{PathNotebookRegistry, ReferenceExecutor};
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

fn fns() -> Rc<FnKernelBackend> {
    let backend = Rc::new(FnKernelBackend::new());
    let to_cents: FnHandler =
        Rc::new(|args| Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 }));
    backend
        .register_fn("to_cents", vec!["value".to_string()], to_cents)
        .unwrap();
    backend
        .register_fn("boom", vec![], Rc::new(|_args| Err("kaboom".to_string())))
        .unwrap();
    backend
}

fn fn_ref(slug: &str, args: EntityMap) -> EntityMap {
    entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => slug.to_string(), REF_ARGS => args }
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn local_executor_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "fn reference executes LOCALLY: direct FnRegistry::invoke_fn call, result entity returned (no frames, no server)"
                    .to_string(),
            ),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                let out = block_on(executor.execute(
                    &fn_ref("to_cents", entity_map! {}),
                    Some(&entity_map! { "value" => 5i64 }),
                ))
                .ok()?;
                if out.get_i64("value") != Some(500) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
        Case {
            test_title: Some(
                "call-time args merge OVER the reference's own args (same merge as the wire seam)"
                    .to_string(),
            ),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                let reference = fn_ref("to_cents", entity_map! { "value" => 1i64 });
                let out = block_on(executor.execute(&reference, Some(&entity_map! { "value" => 7i64 }))).ok()?;
                if out.get_i64("value") != Some(700) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
        Case {
            test_title: Some("unknown slug → ExecutionFailed naming the slug".to_string()),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                match block_on(executor.execute(&fn_ref("nope", entity_map! {}), None)) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg.contains("nope") => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "missing required arg → ExecutionFailed (registry checks required args)".to_string()
            ),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                match block_on(executor.execute(&fn_ref("to_cents", entity_map! {}), None)) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg.contains("missing required arg") => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some("handler error → ExecutionFailed with the handler's message".to_string()),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                match block_on(executor.execute(&fn_ref("boom", entity_map! {}), None)) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg.contains("kaboom") => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "cell reference is server-side (stored notebook) → explicit UnsupportedScheme locally"
                    .to_string(),
            ),
            check: || {
                let executor = LocalReferenceExecutor::new(fns());
                let reference = entity_map! {
                    REFERENCE_SCHEME => SCHEME_CELL.to_string(),
                    REF_CELL => "hook-1".to_string(),
                };
                match block_on(executor.execute(&reference, None)) {
                    Err(PathNotebookError::UnsupportedScheme(s)) if s.contains("cell") => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "end to end: ComposedPathNotebookRuntime::with_local + register_ref + run_at (registry match → local execution)"
                    .to_string(),
            ),
            check: || {
                let mut nb = ComposedPathNotebookRuntime::with_local(fns());
                nb.register_ref("price", "$.store.book[*].price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.store.book[3].price");
                let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 9i64 }), false)).ok()?;
                if out.get_i64("value") != Some(900) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "local_executor_cases",
        "LocalReferenceExecutor — local (in-process, no frames) door of the executor seam (src/adapters/client/local.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.check)() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
