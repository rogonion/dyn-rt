//! Cases for `src/domain/registry.rs` — the `PathNotebookRegistry` PORT's
//! default use cases (`references_at` score order, `reference_at` best match,
//! `run_at` NotFound vs the explicit default) over a `ComposedPathNotebookRuntime`
//! with an fn kernel (no fns registered — only lookup behavior is exercised
//! here; execution is covered by the adapter suites).

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::{FnKernel, fn_ref};
use dyn_rt_notebook_runtime::domain::{LocatorError, NotebookRuntimeError};
use dyn_rt_path::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_path_notebook::adapters::registry::composed::ComposedPathNotebookRuntime;
use dyn_rt_path_notebook::domain::registry::PathNotebookRegistry;
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn registry_port_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "references_at returns ALL matches in score order (exact before wildcard before root)"
                    .to_string(),
            ),
            check: || {
                let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
                nb.register_ref("root", "$", fn_ref("r", entity_map! {}), SetMode::FailIfExists).ok()?;
                nb.register_ref("wild", "$.store.book[*]", fn_ref("w", entity_map! {}), SetMode::FailIfExists).ok()?;
                nb.register_ref("exact", "$.store.book[0].price", fn_ref("e", entity_map! {}), SetMode::FailIfExists).ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
                let names: Vec<String> = nb
                    .references_at(&path)
                    .iter()
                    .map(|(entry, _)| entry.name.clone())
                    .collect();
                if names != ["exact", "wild", "root"] {
                    return Some(format!("order = {names:?}"));
                }
                None
            },
        },
        Case {
            test_title: Some(
                "run_at with no pattern match: NotFound without the flag, explicit default with include_default=true"
                    .to_string(),
            ),
            check: || {
                let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
                nb.register_ref("price", "$.store.book[*].price", fn_ref("p", entity_map! {}), SetMode::FailIfExists).ok()?;
                nb.set_default(fn_ref("fallback", entity_map! {}));
                let path = parse_path(&RegexPathTokenizer, "$.cart.total");
                match block_on(nb.run_at(&path, None, false)) {
                    Err(NotebookRuntimeError::Locator(LocatorError::NotFound(p))) if p == "$.cart.total" => {}
                    other => return Some(format!("expected NotFound, got {other:?}")),
                }
                // the default reference IS executed when include_default=true —
                // the fallback slug is not registered, so execution fails with a
                // dispatcher error (proving the default slot was triggered)
                match block_on(nb.run_at(&path, None, true)) {
                    Err(NotebookRuntimeError::CellExecutor(_)) => None,
                    other => Some(format!("expected dispatcher error from the default, got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "a root-level `$` pattern is just the least-specific match, never an implicit default"
                    .to_string(),
            ),
            check: || {
                let mut nb = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
                nb.register_ref("root", "$", fn_ref("r", entity_map! {}), SetMode::FailIfExists).ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.a.b");
                if nb.reference_at(&path).is_none() {
                    return Some("root pattern should match".to_string());
                }
                if nb.default_reference().is_some() {
                    return Some("default slot should be empty".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "registry_port_cases",
        "PathNotebookRegistry port defaults (src/domain/registry.rs)",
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
