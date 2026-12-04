//! Cases for `src/domain/registry.rs` — the `PathContentsService` PORT's
//! default use cases (`references_at` score order, `reference_at` best match,
//! `run_at` NotFound vs the explicit default) over a `ComposedPathContentsService`
//! with an fn kernel (no fns registered — only lookup behavior is exercised
//! here; execution is covered by the adapter suites).

use dyn_rt_jsonpath::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_jsonpath_notebook::adapters::contents::composed::ComposedPathContentsService;
use dyn_rt_jsonpath_notebook::domain::contents::PathContentsService;
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::fn_ref;
use dyn_rt_notebook_runtime::domain::{NotebookRuntimeError, SourceError};
use dyn_rt_reflect::entity_map;
use dyn_rt_rust_fn::FnSource;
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
                let nb = ComposedPathContentsService::new(FnSource::new(), dyn_rt_rust_fn::FnKernel::new());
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
                use dyn_rt_notebook_runtime::adapters::runtimes::handler;
                let source = FnSource::new().register(
                    "fallback",
                    &[],
                    handler(|_ctx, _args| Ok(dyn_rt_reflect::entity_map! { "value" => 700i64 })),
                );
                let mut nb = ComposedPathContentsService::new(source, dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref("price", "$.store.book[*].price", fn_ref("p", entity_map! {}), SetMode::FailIfExists).ok()?;
                nb.set_default(fn_ref("fallback", entity_map! {}));
                let path = parse_path(&RegexPathTokenizer, "$.cart.total");
                match block_on(nb.run_at(&path, None, false)) {
                    Err(NotebookRuntimeError::Source(SourceError::NotFound(p))) if p == "$.cart.total" => {}
                    other => return Some(format!("expected NotFound, got {other:?}")),
                }
                // the default reference IS executed when include_default=true —
                // the registered fallback runs and returns its value
                match block_on(nb.run_at(&path, None, true)) {
                    Ok(out) if out.get_i64("value") == Some(700) => None,
                    other => Some(format!("expected the default to run (value 700), got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "cell_at resolves the best-match reference to the CELL through the source service (pointer embedded)"
                    .to_string(),
            ),
            check: || {
                use dyn_rt_notebook_runtime::adapters::runtimes::handler;
                use dyn_rt_notebook_runtime::domain::nbformat::{DYNRT_FN, DYNRT_HANDLER, DYNRT_METADATA, CELL_METADATA};
                let source = FnSource::new().register(
                    "echo",
                    &[],
                    handler(|_ctx, _args| Ok(entity_map! { "value" => 1i64 })),
                );
                let nb = ComposedPathContentsService::new(source, dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref("price", "$.price", fn_ref("echo", entity_map! {}), SetMode::FailIfExists).ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.price");
                let cell = block_on(nb.cell_at(&path, false)).ok()?;
                let dynrt = cell
                    .get(CELL_METADATA)
                    .and_then(|m| m.reflect_as_any().downcast_ref::<dyn_rt_notebook_runtime::domain::EntityMap>())
                    .and_then(|m| m.get(DYNRT_METADATA))
                    .and_then(|d| d.reflect_as_any().downcast_ref::<dyn_rt_notebook_runtime::domain::EntityMap>());
                match dynrt {
                    Some(d) if d.get_str(DYNRT_FN) == Some("echo") && d.get(DYNRT_HANDLER).is_some() => None,
                    other => Some(format!("cell dynrt wrong: {other:?}")),
                }
            },
        },
        Case {
            test_title: Some(
                "a root-level `$` pattern is just the least-specific match, never an implicit default"
                    .to_string(),
            ),
            check: || {
                let nb = ComposedPathContentsService::new(FnSource::new(), dyn_rt_rust_fn::FnKernel::new());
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
        "PathContentsService port defaults (src/domain/registry.rs)",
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

// ---------------------------------------------------------------------------
// Streaming (ADR 0011 amd 10): run_at_events streams the execution's outputs
// as events into the sink, same resolution as run_at.
// ---------------------------------------------------------------------------

#[test]
fn run_at_events_cases() {
    use dyn_rt_notebook_runtime::adapters::runtimes::handler;
    use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
    use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
    use dyn_rt_reflect::entity_map;
    use dyn_rt_rust_fn::FnSource;

    type Case = (Option<String>, fn() -> Option<String>);
    let test_data: Vec<Case> = vec![
        (
            Some(
                "run_at_events streams the fn handler's outputs then the final Result; resolution identical to run_at"
                    .to_string(),
            ),
            || {
                let kernel = FnSource::new().register(
                    "report",
                    &[],
                    handler(|_ctx, args| {
                        Ok(entity_map! {
                            "outputs" => vec![entity_map! { "output_type" => "stream".to_string(), "name" => "stdout".to_string(), "text" => format!("value={}\n", args.get_i64("value").unwrap_or(0)) }],
                            "value" => args.get_i64("value").unwrap_or(0) * 10,
                        })
                    }),
                );
                let nb = ComposedPathContentsService::new(kernel, dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref("price", "$.price", fn_ref("report", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.price");
                let (sink, log) = CollectSink::new();
                let out = block_on(nb.run_at_events(&path, Some(&entity_map! { "value" => 5i64 }), false, &sink)).ok()?;
                if out.get_i64("value") != Some(50) {
                    return Some("result wrong".to_string());
                }
                let events = log.borrow();
                if events.len() != 2 {
                    return Some(format!("events = {}", events.len()));
                }
                match &events[0] {
                    OutputEvent::Stream { text, .. } if text == "value=5\n" => {}
                    other => return Some(format!("event0 = {other:?}")),
                }
                match &events[1] {
                    OutputEvent::Result { data } if data.get_i64("value") == Some(50) => None,
                    other => Some(format!("event1 = {other:?}")),
                }
            },
        ),
        (
            Some("run_at_events on an unmatched path without the flag → same NotFound as run_at".to_string()),
            || {
                let nb = ComposedPathContentsService::new(FnSource::new(), dyn_rt_rust_fn::FnKernel::new());
                let path = parse_path(&RegexPathTokenizer, "$.nope");
                let (sink, log) = CollectSink::new();
                match block_on(nb.run_at_events(&path, None, false, &sink)) {
                    Err(NotebookRuntimeError::Source(SourceError::NotFound(p))) if p == "$.nope" => {}
                    other => return Some(format!("got {other:?}")),
                }
                if !log.borrow().is_empty() {
                    return Some("no events should stream on a resolution failure".to_string());
                }
                None
            },
        ),
    ];
    let mut report = TestReport::new(
        "run_at_events_cases",
        "run_at_events streaming variant of the registry port (src/domain/registry.rs)",
    );
    for (title, check) in &test_data {
        let title = new_test_title!(title.clone());
        report.begin_case(title.clone());
        match check() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
