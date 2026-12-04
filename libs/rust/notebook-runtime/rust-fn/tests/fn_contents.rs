//! Adapter suite for `src/contents.rs` (ADR 0011 amendment 18): the fn
//! registry exposed as a `ContentsService` — `save` registers a function,
//! `delete` unregisters, `list` enumerates `{fn: slug}` references, and
//! `retrieve` proxies to the `SourceService` impl (the source still owns cell
//! resolution). Plus: `FnBackend::into_runtime()` registers the fn source as
//! the default CONTENTS service of the shared runtime.

use std::rc::Rc;

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::REF_FN;
use dyn_rt_notebook_runtime::adapters::runtimes::{
    ComposedNotebookRuntime, Handler, InlineHandler, handler,
};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_HANDLER, DYNRT_METADATA, DYNRT_REQUIRED_ARGS,
};
use dyn_rt_notebook_runtime::domain::{ContentsService, EntityMap, NotebookRuntime, box_reflect};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::{FnBackend, FnKernel, FnSource};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A content cell carrying the handler pointer + required args, as `save`
/// expects: `metadata.dynrt = {handler, required_args}`.
fn handler_cell(handler: Box<dyn Handler>, required_args: &[&str]) -> EntityMap {
    let mut dynrt = EntityMap::new();
    dynrt.insert(DYNRT_HANDLER, box_reflect(InlineHandler(Rc::from(handler))));
    dynrt.insert(
        DYNRT_REQUIRED_ARGS,
        box_reflect(
            required_args
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
        ),
    );
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        CELL_ID => "cell".to_string(),
        "source" => "".to_string(),
        CELL_METADATA => metadata,
    }
}

fn add_handler() -> Box<dyn Handler> {
    handler(|_ctx, args| {
        Ok(
            entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) },
        )
    })
}

#[derive(Default)]
struct Probe {
    list_slugs: Vec<String>,
    save_err: Option<String>,
    delete_err: Option<String>,
    retrieve_cell_id: Option<String>,
    retrieve_has_handler: Option<bool>,
    retrieve_err: Option<String>,
    run_value: Option<i64>,
    run_err: Option<String>,
    runtime_list_slugs: Vec<String>,
}

#[derive(Default)]
struct Expected {
    list_slugs: Option<Vec<String>>,
    save_err_contains: Option<String>,
    delete_err_contains: Option<String>,
    retrieve_cell_id: Option<String>,
    retrieve_has_handler: Option<bool>,
    retrieve_err_contains: Option<String>,
    run_value: Option<i64>,
    run_err_contains: Option<String>,
    runtime_list_slugs: Option<Vec<String>>,
}

struct Case {
    test_title: Option<String>,
    run: Box<dyn FnOnce() -> Probe>,
    expected: Expected,
}

fn check(report: &mut TestReport, probe: &Probe, expected: &Expected) {
    fn check_opt(
        report: &mut TestReport,
        name: &str,
        got: &Option<String>,
        want_contains: &Option<String>,
    ) {
        if let Some(want) = want_contains {
            match got {
                Some(got) if got.contains(want) => {}
                other => report.fail_case(format!(
                    "{name}: expected to contain {want:?}, got {other:?}"
                )),
            }
        }
    }
    if let Some(want) = &expected.list_slugs {
        if &probe.list_slugs != want {
            report.fail_case(format!(
                "list_slugs: expected {want:?}, got {:?}",
                probe.list_slugs
            ));
        }
    }
    check_opt(
        report,
        "save_err",
        &probe.save_err,
        &expected.save_err_contains,
    );
    check_opt(
        report,
        "delete_err",
        &probe.delete_err,
        &expected.delete_err_contains,
    );
    if let Some(want) = &expected.retrieve_cell_id {
        if probe.retrieve_cell_id.as_deref() != Some(want) {
            report.fail_case(format!(
                "retrieve_cell_id: expected {want:?}, got {:?}",
                probe.retrieve_cell_id
            ));
        }
    }
    if let Some(want) = expected.retrieve_has_handler {
        if probe.retrieve_has_handler != Some(want) {
            report.fail_case(format!(
                "retrieve_has_handler: expected {want}, got {:?}",
                probe.retrieve_has_handler
            ));
        }
    }
    check_opt(
        report,
        "retrieve_err",
        &probe.retrieve_err,
        &expected.retrieve_err_contains,
    );
    if let Some(want) = expected.run_value {
        if probe.run_value != Some(want) {
            report.fail_case(format!(
                "run_value: expected {want}, got {:?}",
                probe.run_value
            ));
        }
    }
    check_opt(
        report,
        "run_err",
        &probe.run_err,
        &expected.run_err_contains,
    );
    if let Some(want) = &expected.runtime_list_slugs {
        if &probe.runtime_list_slugs != want {
            report.fail_case(format!(
                "runtime_list_slugs: expected {want:?}, got {:?}",
                probe.runtime_list_slugs
            ));
        }
    }
}

fn list_slugs(source: &FnSource) -> Vec<String> {
    let mut slugs = block_on(ContentsService::list(source))
        .expect("list")
        .iter()
        .filter_map(|r| r.get_str(REF_FN).map(|s| s.to_string()))
        .collect::<Vec<_>>();
    slugs.sort();
    slugs
}

fn retrieve_has_handler(cell: &EntityMap) -> Option<bool> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .and_then(|m| m.get(DYNRT_METADATA).map(|d| d.reflect_clone()))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .map(|d| d.contains_key(DYNRT_HANDLER))
}

#[test]
fn fn_contents_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some("save registers the slug; list enumerates it; the registered fn then runs".to_string()),
            run: Box::new(|| {
                let source = FnSource::new();
                block_on(ContentsService::save(
                    &source,
                    &entity_map! { REF_FN => "add".to_string() },
                    &handler_cell(add_handler(), &["a", "b"]),
                ))
                .expect("save");
                let slugs = list_slugs(&source);
                let reference = entity_map! { REF_FN => "add".to_string(), "args" => entity_map! { "a" => 1i64, "b" => 2i64 } };
                // same registry shared between the contents service and the source
                let runtime = ComposedNotebookRuntime::with_contents(
                    source.clone(),
                    source,
                    FnKernel::new(),
                );
                let outcome = block_on(runtime.run(&reference));
                match outcome {
                    Ok(result) => Probe {
                        list_slugs: slugs,
                        run_value: result.get_i64("value"),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        list_slugs: slugs,
                        run_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                list_slugs: Some(vec!["add".to_string()]),
                run_value: Some(3),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some("save without an 'fn' slug is an unsupported reference; delete of an unknown slug is NotFound".to_string()),
            run: Box::new(|| {
                let source = FnSource::new();
                let save_err = block_on(ContentsService::save(
                    &source,
                    &entity_map! { "nope" => true },
                    &handler_cell(add_handler(), &[]),
                ))
                .err()
                .map(|e| e.to_string());
                let delete_err = block_on(ContentsService::delete(
                    &source,
                    &entity_map! { REF_FN => "ghost".to_string() },
                ))
                .err()
                .map(|e| e.to_string());
                Probe {
                    save_err,
                    delete_err,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                save_err_contains: Some("unsupported reference".to_string()),
                delete_err_contains: Some("content not found".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some("delete unregisters the slug; retrieve then reports source NotFound".to_string()),
            run: Box::new(|| {
                let source = FnSource::new().register("add", &["a", "b"], add_handler());
                block_on(ContentsService::delete(
                    &source,
                    &entity_map! { REF_FN => "add".to_string() },
                ))
                .expect("delete");
                let slugs = list_slugs(&source);
                let retrieve_err = block_on(ContentsService::retrieve(
                    &source,
                    &entity_map! { REF_FN => "add".to_string() },
                ))
                .err()
                .map(|e| e.to_string());
                Probe {
                    list_slugs: slugs,
                    retrieve_err,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                list_slugs: Some(vec![]),
                retrieve_err_contains: Some("no fn registered for slug".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some("retrieve proxies to the source: the resolved cell carries the handler pointer".to_string()),
            run: Box::new(|| {
                let source = FnSource::new().register("add", &["a", "b"], add_handler());
                let outcome = block_on(ContentsService::retrieve(
                    &source,
                    &entity_map! { REF_FN => "add".to_string(), "args" => entity_map! {} },
                ));
                match outcome {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_has_handler: retrieve_has_handler(&cell),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("add".to_string()),
                retrieve_has_handler: Some(true),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "FnBackend::into_runtime registers the fn source as the default contents service of the shared runtime"
                    .to_string(),
            ),
            run: Box::new(|| {
                let runtime = FnBackend::new()
                    .register("add", &["a", "b"], add_handler())
                    .into_runtime();
                let slugs = block_on(runtime.contents().list())
                    .expect("list")
                    .iter()
                    .filter_map(|r| r.get_str(REF_FN).map(|s| s.to_string()))
                    .collect::<Vec<_>>();
                // and a save through the runtime's contents router lands in the same registry
                block_on(runtime.contents().save(
                    &entity_map! { REF_FN => "mul".to_string() },
                    &handler_cell(
                        handler(|_ctx, args| {
                            Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) * args.get_i64("b").unwrap_or(0) })
                        }),
                        &["a", "b"],
                    ),
                ))
                .expect("save via runtime");
                let mut slugs = slugs;
                slugs.extend(
                    block_on(runtime.contents().list())
                        .expect("list again")
                        .iter()
                        .filter_map(|r| r.get_str(REF_FN).map(|s| s.to_string())),
                );
                slugs.sort();
                slugs.dedup();
                let outcome = block_on(runtime.run(&entity_map! {
                    REF_FN => "mul".to_string(),
                    "args" => entity_map! { "a" => 6i64, "b" => 7i64 },
                }));
                let (run_value, run_err) = match outcome {
                    Ok(result) => (result.get_i64("value"), None),
                    Err(err) => (None, Some(err.to_string())),
                };
                Probe {
                    runtime_list_slugs: slugs,
                    run_value,
                    run_err,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                runtime_list_slugs: Some(vec!["add".to_string(), "mul".to_string()]),
                run_value: Some(42),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "fn_contents_cases",
        "Adapter suite for src/contents.rs: FnSource as a ContentsService (fn registry as content)",
    );
    for case in test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
