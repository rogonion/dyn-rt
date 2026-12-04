//! Adapter suite for the CORE `ContentsService` impl of
//! `ComposedPathContentsService` (`src/adapters/contents/composed.rs`, ADR
//! 0011 amendment 18 / ADR 0013 amendment 7): the path → reference store as a
//! contents overrider — `save`/`delete`/`list` manage path entries,
//! `retrieve({path})` scores the store and proxies the winning reference to
//! the runtime's contents/sources, and it can be registered into any
//! `ComposedNotebookRuntime` as a contents service.

use dyn_rt_jsonpath::SetMode;
use dyn_rt_jsonpath_notebook::adapters::composed::{
    ComposedPathContentsService, JSONPATH_CONTENTS_ID,
};
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::REF_CONTENT;
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::adapters::runtimes::{fn_ref, handler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_HANDLER, DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::domain::{ContentsService, EntityMap, NotebookRuntime};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_rust_fn::FnSource;
use dyn_rt_test_support::{TestReport, new_test_title};

fn normalize_source() -> FnSource {
    FnSource::new().register(
        "normalize",
        &["value"],
        handler(|_ctx, args| {
            Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })
        }),
    )
}

fn has_handler(cell: &EntityMap) -> Option<bool> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .and_then(|m| m.get(DYNRT_METADATA).map(|d| d.reflect_clone()))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .map(|d| d.contains_key(DYNRT_HANDLER))
}

#[derive(Default)]
struct Probe {
    listed: Vec<String>,
    retrieve_cell_id: Option<String>,
    retrieve_has_handler: Option<bool>,
    retrieve_err: Option<String>,
    save_err: Option<String>,
    delete_err: Option<String>,
    run_value: Option<i64>,
    run_err: Option<String>,
    descriptor_kind: Option<String>,
}

#[derive(Default)]
struct Expected {
    listed: Option<Vec<String>>,
    retrieve_cell_id: Option<String>,
    retrieve_has_handler: Option<bool>,
    retrieve_err_contains: Option<String>,
    save_err_contains: Option<String>,
    delete_err_contains: Option<String>,
    run_value: Option<i64>,
    run_err_contains: Option<String>,
    descriptor_kind: Option<String>,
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
    if let Some(want) = &expected.listed {
        let mut got = probe.listed.clone();
        got.sort();
        let mut want = want.clone();
        want.sort();
        if got != want {
            report.fail_case(format!("listed: expected {want:?}, got {got:?}"));
        }
    }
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
    if let Some(want) = &expected.descriptor_kind {
        if probe.descriptor_kind.as_deref() != Some(want) {
            report.fail_case(format!(
                "descriptor_kind: expected {want:?}, got {:?}",
                probe.descriptor_kind
            ));
        }
    }
}

fn listed_paths(nb: &ComposedPathContentsService) -> Vec<String> {
    block_on(ContentsService::list(nb))
        .expect("list")
        .iter()
        .filter_map(|r| r.get_str("path").map(|s| s.to_string()))
        .collect()
}

#[test]
fn path_contents_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "save({path}, reference) stores a path entry; retrieve({path}) scores it and proxies to the fn source"
                    .to_string(),
            ),
            run: Box::new(|| {
                let nb = ComposedPathContentsService::new(normalize_source(), dyn_rt_rust_fn::FnKernel::new());
                block_on(ContentsService::save(
                    &nb,
                    &entity_map! { "path" => "$.price".to_string() },
                    &fn_ref("normalize", entity_map! {}),
                ))
                .expect("save");
                let listed = listed_paths(&nb);
                let outcome = block_on(ContentsService::retrieve(
                    &nb,
                    &entity_map! { "path" => "$.price".to_string() },
                ));
                match outcome {
                    Ok(cell) => Probe {
                        listed,
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_has_handler: has_handler(&cell),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        listed,
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                listed: Some(vec!["$.price".to_string()]),
                retrieve_cell_id: Some("normalize".to_string()),
                retrieve_has_handler: Some(true),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "delete({path}) removes the entry; a later retrieve({path}) no longer resolves it".to_string(),
            ),
            run: Box::new(|| {
                let nb = ComposedPathContentsService::new(normalize_source(), dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref(
                    "p",
                    "$.price",
                    fn_ref("normalize", entity_map! {}),
                    SetMode::FailIfExists,
                )
                .expect("register");
                block_on(ContentsService::delete(&nb, &entity_map! { "path" => "$.price".to_string() }))
                    .expect("delete");
                let listed = listed_paths(&nb);
                let delete_again = block_on(ContentsService::delete(
                    &nb,
                    &entity_map! { "path" => "$.price".to_string() },
                ))
                .err()
                .map(|e| e.to_string());
                Probe {
                    listed,
                    delete_err: delete_again,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                listed: Some(vec![]),
                delete_err_contains: Some("content not found".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "save without a 'path' prop is an unsupported reference".to_string(),
            ),
            run: Box::new(|| {
                let nb = ComposedPathContentsService::new(normalize_source(), dyn_rt_rust_fn::FnKernel::new());
                let save_err = block_on(ContentsService::save(
                    &nb,
                    &entity_map! { "nope" => true },
                    &fn_ref("normalize", entity_map! {}),
                ))
                .err()
                .map(|e| e.to_string());
                Probe {
                    save_err,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                save_err_contains: Some("unsupported reference".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "registered into a ComposedNotebookRuntime, the jsonpath contents routes {path} lookups and CRUDs through the runtime's contents port"
                    .to_string(),
            ),
            run: Box::new(|| {
                let nb = ComposedPathContentsService::new(normalize_source(), dyn_rt_rust_fn::FnKernel::new());
                nb.register_ref(
                    "p",
                    "$.price",
                    fn_ref("normalize", entity_map! {}),
                    SetMode::FailIfExists,
                )
                .expect("register");
                let descriptor = ContentsService::descriptor(&nb);
                let mut runtime = ComposedNotebookRuntime::new();
                runtime.register_contents(Box::new(nb)).expect("register contents");
                runtime.set_default_contents(JSONPATH_CONTENTS_ID).expect("default contents");
                // save a new entry THROUGH the runtime's contents router
                block_on(runtime.contents().save(
                    &entity_map! { "path" => "$.total".to_string() },
                    &fn_ref("normalize", entity_map! {}),
                ))
                .expect("save via runtime");
                let mut listed = block_on(runtime.contents().list())
                    .expect("list via runtime")
                    .iter()
                    .filter_map(|r| r.get_str("path").map(|s| s.to_string()))
                    .collect::<Vec<_>>();
                listed.sort();
                // retrieve a {path} reference through the runtime router → proxies into the
                // jsonpath contents → scores → proxies to the fn source
                let outcome = block_on(runtime.contents().retrieve(&entity_map! {
                    "path" => "$.total".to_string(),
                }));
                let (retrieve_cell_id, retrieve_has_handler, retrieve_err) = match outcome {
                    Ok(cell) => (
                        cell.get_str(CELL_ID).map(|s| s.to_string()),
                        has_handler(&cell),
                        None,
                    ),
                    Err(err) => (None, None, Some(err.to_string())),
                };
                // and the full run pipeline executes it: {content: "jsonpath", path} → cell → fn kernel
                let args = entity_map! { "value" => 2i64 };
                let run_outcome = block_on(runtime.run_with_args(
                    &entity_map! {
                        REF_CONTENT => JSONPATH_CONTENTS_ID.to_string(),
                        "path" => "$.total".to_string(),
                    },
                    &args,
                ));
                // the runtime has NO kernel registered in this case — expect a dispatch error,
                // which still proves the contents routing resolved the cell
                let (run_value, run_err) = match run_outcome {
                    Ok(result) => (result.get_i64("value"), None),
                    Err(err) => (None, Some(err.to_string())),
                };
                Probe {
                    listed,
                    retrieve_cell_id,
                    retrieve_has_handler,
                    retrieve_err,
                    run_value,
                    run_err,
                    descriptor_kind: descriptor.get_str("kind").map(|s| s.to_string()),
                    ..Probe::default()
                }
            }),
            expected: Expected {
                listed: Some(vec!["$.price".to_string(), "$.total".to_string()]),
                retrieve_cell_id: Some("normalize".to_string()),
                retrieve_has_handler: Some(true),
                descriptor_kind: Some("contents".to_string()),
                run_err_contains: Some("kernel".to_string()),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "path_contents_cases",
        "Adapter suite for the core ContentsService impl of ComposedPathContentsService (src/adapters/contents/composed.rs)",
    );
    for case in test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
