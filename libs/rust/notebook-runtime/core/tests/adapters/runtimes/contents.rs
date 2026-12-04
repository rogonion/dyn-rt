//! Adapter suite for the `ContentsService` PORT + the composed runtime's
//! contents router (`src/adapters/runtimes/composed.rs`, ADR 0011 amendment
//! 18): the runtime's `contents()` is itself a `ContentsService` that routes
//! fetch-by-reference through the registered contents services (hints →
//! scheme → default), falling back to the source registry, and that exposes
//! CRUD (`save`/`delete`/`list`) against the picked contents service.

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::{REF_CONTENT, REF_CONTENTS};
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::adapters::runtimes::testkit::{
    MockContents, MockKernel, MockSource, handler,
};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_ARGS, DYNRT_CONTRACT, DYNRT_FN, DYNRT_METADATA, DYNRT_SOURCE,
};
use dyn_rt_notebook_runtime::{EntityMap, NotebookRuntime, box_reflect, content_id_of, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

// ---------------------------------------------------------------------------
// Builders
// ---------------------------------------------------------------------------

fn cell_with_dynrt(id: &str, dynrt: EntityMap) -> EntityMap {
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        CELL_ID => id.to_string(),
        "source" => "".to_string(),
        CELL_METADATA => metadata,
    }
}

fn callable_cell(id: &str, slug: &str, args: EntityMap) -> EntityMap {
    cell_with_dynrt(
        id,
        entity_map! {
            DYNRT_CONTRACT => "fn".to_string(),
            DYNRT_FN => slug.to_string(),
            DYNRT_ARGS => args,
        },
    )
}

/// A runtime with a MockSource (`{notebook, cell}` refs) + MockKernel as
/// defaults, plus the given contents services registered (last one default
/// when `default_contents` is set).
fn runtime_with(
    source: MockSource,
    kernel: MockKernel,
    contents: Vec<MockContents>,
    default_contents: Option<&str>,
) -> ComposedNotebookRuntime {
    let mut runtime = ComposedNotebookRuntime::with(source, kernel);
    for contents in contents {
        runtime
            .register_contents(Box::new(contents))
            .expect("register contents");
    }
    if let Some(id) = default_contents {
        runtime
            .set_default_contents(id)
            .expect("set default contents");
    }
    runtime
}

// ---------------------------------------------------------------------------
// Case plumbing
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Probe {
    list_ids: Vec<String>,
    list_kinds: Vec<String>,
    set_default_err: Option<String>,
    unregister_err: Option<String>,
    retrieve_cell_id: Option<String>,
    retrieve_content: Option<String>,
    retrieve_source: Option<String>,
    retrieve_err: Option<String>,
    crud_list: Vec<String>,
    crud_err: Option<String>,
    run_value: Option<i64>,
    run_err: Option<String>,
}

#[derive(Default)]
struct Expected {
    list_ids: Option<Vec<String>>,
    list_kinds: Option<Vec<String>>,
    set_default_err_contains: Option<String>,
    unregister_err_contains: Option<String>,
    retrieve_cell_id: Option<String>,
    retrieve_content: Option<String>,
    retrieve_source: Option<String>,
    retrieve_err_contains: Option<String>,
    crud_list: Option<Vec<String>>,
    crud_err_contains: Option<String>,
    run_value: Option<i64>,
    run_err_contains: Option<String>,
}

struct ContentsCase {
    test_title: Option<String>,
    run: Box<dyn FnOnce() -> Probe>,
    expected: Expected,
}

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

fn check(report: &mut TestReport, probe: &Probe, expected: &Expected) {
    if let Some(want) = &expected.list_ids {
        if &probe.list_ids != want {
            report.fail_case(format!(
                "list_ids: expected {want:?}, got {:?}",
                probe.list_ids
            ));
        }
    }
    if let Some(want) = &expected.list_kinds {
        if &probe.list_kinds != want {
            report.fail_case(format!(
                "list_kinds: expected {want:?}, got {:?}",
                probe.list_kinds
            ));
        }
    }
    check_opt(
        report,
        "set_default_err",
        &probe.set_default_err,
        &expected.set_default_err_contains,
    );
    check_opt(
        report,
        "unregister_err",
        &probe.unregister_err,
        &expected.unregister_err_contains,
    );
    if let Some(want) = &expected.retrieve_cell_id {
        if probe.retrieve_cell_id.as_deref() != Some(want) {
            report.fail_case(format!(
                "retrieve_cell_id: expected {want:?}, got {:?}",
                probe.retrieve_cell_id
            ));
        }
    }
    if let Some(want) = &expected.retrieve_content {
        if probe.retrieve_content.as_deref() != Some(want) {
            report.fail_case(format!(
                "retrieve_content: expected {want:?}, got {:?}",
                probe.retrieve_content
            ));
        }
    }
    if let Some(want) = &expected.retrieve_source {
        if probe.retrieve_source.as_deref() != Some(want) {
            report.fail_case(format!(
                "retrieve_source: expected {want:?}, got {:?}",
                probe.retrieve_source
            ));
        }
    }
    check_opt(
        report,
        "retrieve_err",
        &probe.retrieve_err,
        &expected.retrieve_err_contains,
    );
    if let Some(want) = &expected.crud_list {
        let mut got = probe.crud_list.clone();
        got.sort();
        let mut want = want.clone();
        want.sort();
        if got != want {
            report.fail_case(format!("crud_list: expected {want:?}, got {got:?}"));
        }
    }
    check_opt(
        report,
        "crud_err",
        &probe.crud_err,
        &expected.crud_err_contains,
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
}

fn dynrt_of(cell: &EntityMap) -> Option<EntityMap> {
    let metadata = cell
        .get(CELL_METADATA)?
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .cloned()?;
    let dynrt = metadata
        .get(DYNRT_METADATA)?
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .cloned()?;
    Some(dynrt)
}

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

#[test]
fn contents_router_cases() {
    let test_data: Vec<ContentsCase> = vec![
        ContentsCase {
            test_title: Some(
                "register_contents/list_contents report descriptors; set_default_contents on an unknown id errors"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut runtime = ComposedNotebookRuntime::new();
                runtime
                    .register_contents(Box::new(MockContents::new()))
                    .expect("register");
                let bad_default = runtime.set_default_contents("nope").err().map(|e| e.to_string());
                let good_default = runtime.set_default_contents("mock-contents");
                assert!(good_default.is_ok());
                let listed = runtime.list_contents().expect("list contents again");
                Probe {
                    list_ids: listed.iter().filter_map(|d| d.get_str("id").map(|s| s.to_string())).collect(),
                    list_kinds: listed.iter().filter_map(|d| d.get_str("kind").map(|s| s.to_string())).collect(),
                    set_default_err: bad_default,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                list_ids: Some(vec!["mock-contents".to_string()]),
                list_kinds: Some(vec!["contents".to_string()]),
                set_default_err_contains: Some("content not found".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "unregister_contents removes it and clears it as default; unknown id errors".to_string(),
            ),
            run: Box::new(|| {
                let mut runtime = ComposedNotebookRuntime::new();
                runtime
                    .register_contents(Box::new(MockContents::new()))
                    .expect("register");
                runtime.set_default_contents("mock-contents").expect("default");
                let bad = runtime.unregister_contents("nope").err().map(|e| e.to_string());
                runtime.unregister_contents("mock-contents").expect("unregister");
                let listed = runtime.list_contents().expect("list");
                Probe {
                    unregister_err: bad,
                    list_ids: listed.iter().filter_map(|d| d.get_str("id").map(|s| s.to_string())).collect(),
                    ..Probe::default()
                }
            }),
            expected: Expected {
                unregister_err_contains: Some("content not found".to_string()),
                list_ids: Some(vec![]),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "retrieve routes by the `content` hint to the picked contents service and stamps metadata.dynrt.content"
                    .to_string(),
            ),
            run: Box::new(|| {
                let contents = MockContents::new();
                contents.store.borrow_mut().insert(
                    "c1".to_string(),
                    cell_with_dynrt("c1", entity_map! { DYNRT_CONTRACT => "fn".to_string() }),
                );
                let runtime = runtime_with(MockSource::new(), MockKernel::new(), vec![contents], None);
                let reference = entity_map! { REF_CONTENT => "mock-contents".to_string(), "id" => "c1".to_string() };
                let outcome = block_on(runtime.contents().retrieve(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_content: content_id_of(&cell).map(|s| s.to_string()),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("c1".to_string()),
                retrieve_content: Some("mock-contents".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "retrieve routes by the ordered `contents` id hints (first registered hint wins)".to_string(),
            ),
            run: Box::new(|| {
                let contents = MockContents::new();
                contents.store.borrow_mut().insert(
                    "c1".to_string(),
                    cell_with_dynrt("from-hint", entity_map! {}),
                );
                let mut runtime = ComposedNotebookRuntime::new();
                runtime.register_contents(Box::new(contents)).expect("register");
                // unknown hints are skipped; the first REGISTERED hint wins
                let reference = entity_map! {
                    REF_CONTENTS => vec!["nope".to_string(), "mock-contents".to_string()],
                    "id" => "c1".to_string(),
                };
                let outcome = block_on(runtime.contents().retrieve(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_content: content_id_of(&cell).map(|s| s.to_string()),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("from-hint".to_string()),
                retrieve_content: Some("mock-contents".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "the default contents service claims schemeless references when no hints are present"
                    .to_string(),
            ),
            run: Box::new(|| {
                let contents = MockContents::new();
                contents.store.borrow_mut().insert(
                    "c9".to_string(),
                    cell_with_dynrt("c9", entity_map! {}),
                );
                let runtime = runtime_with(
                    MockSource::new(),
                    MockKernel::new(),
                    vec![contents],
                    Some("mock-contents"),
                );
                let reference = entity_map! { "id" => "c9".to_string() };
                let outcome = block_on(runtime.contents().retrieve(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_content: content_id_of(&cell).map(|s| s.to_string()),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("c9".to_string()),
                retrieve_content: Some("mock-contents".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "a contents NotFound falls back to the source registry (contents curates, sources own cells)"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut source = MockSource::new();
                source.add("nb", "c1", callable_cell("c1", "add", entity_map! {}));
                let runtime = runtime_with(
                    source,
                    MockKernel::new(),
                    vec![MockContents::new()],
                    Some("mock-contents"),
                );
                // the default contents has no "missing" entry; the {notebook, cell} props
                // still reach the source through the fallback
                let reference = entity_map! {
                    "id" => "missing".to_string(),
                    "notebook" => "nb".to_string(),
                    "cell" => "c1".to_string(),
                };
                let outcome = block_on(runtime.contents().retrieve(&reference));
                match outcome {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        retrieve_source: dynrt_of(&cell)
                            .and_then(|d| d.get_str(DYNRT_SOURCE).map(|s| s.to_string())),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        retrieve_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("c1".to_string()),
                retrieve_source: Some("mock".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "save/delete/list through runtime.contents() CRUD the picked (default) contents service"
                    .to_string(),
            ),
            run: Box::new(|| {
                let runtime = runtime_with(
                    MockSource::new(),
                    MockKernel::new(),
                    vec![MockContents::new()],
                    Some("mock-contents"),
                );
                let contents = runtime.contents();
                block_on(contents.save(
                    &entity_map! { "id" => "a".to_string() },
                    &cell_with_dynrt("a", entity_map! {}),
                ))
                .expect("save a");
                block_on(contents.save(
                    &entity_map! { "id" => "b".to_string() },
                    &cell_with_dynrt("b", entity_map! {}),
                ))
                .expect("save b");
                let delete_missing = block_on(contents.delete(&entity_map! { "id" => "zz".to_string() }))
                    .err()
                    .map(|e| e.to_string());
                block_on(contents.delete(&entity_map! { "id" => "a".to_string() })).expect("delete a");
                let listed = block_on(contents.list())
                    .expect("list")
                    .iter()
                    .filter_map(|r| r.get_str("id").map(|s| s.to_string()))
                    .collect();
                Probe {
                    crud_list: listed,
                    crud_err: delete_missing,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                crud_list: Some(vec!["b".to_string()]),
                crud_err_contains: Some("content not found".to_string()),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "run_with_args fetches the cell through the contents router and executes it on the default kernel"
                    .to_string(),
            ),
            run: Box::new(|| {
                let contents = MockContents::new();
                contents.store.borrow_mut().insert(
                    "fn-cell".to_string(),
                    callable_cell("add", "add", entity_map! {}),
                );
                let kernel = MockKernel::new().with_handler(
                    "add",
                    handler(|_ctx, args| {
                        Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
                    }),
                );
                let runtime = runtime_with(MockSource::new(), kernel, vec![contents], Some("mock-contents"));
                let reference = entity_map! { "id" => "fn-cell".to_string() };
                let args = entity_map! { "a" => 1i64, "b" => 2i64 };
                match block_on(runtime.run_with_args(&reference, &args)) {
                    Ok(result) => Probe {
                        run_value: result.get_i64("value"),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        run_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                run_value: Some(3),
                ..Expected::default()
            },
        },
        ContentsCase {
            test_title: Some(
                "run against a {notebook, cell} reference still works with contents registered (source fallback in the run pipeline)"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut source = MockSource::new();
                source.add("nb", "get", callable_cell("get", "get", entity_map! {}));
                let kernel = MockKernel::new().with_handler(
                    "get",
                    handler(|_ctx, args| Ok(entity_map! { "value" => args.get_i64("x").unwrap_or(-1) })),
                );
                let runtime = runtime_with(source, kernel, vec![MockContents::new()], Some("mock-contents"));
                let reference = entity_map! { "notebook" => "nb".to_string(), "cell" => "get".to_string() };
                // default contents is picked, misses on {notebook, cell}, falls back to source
                let args = entity_map! { "x" => 9i64 };
                match block_on(runtime.run_with_args(&reference, &args)) {
                    Ok(result) => Probe {
                        run_value: result.get_i64("value"),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        run_err: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                run_value: Some(9),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "contents_router_cases",
        "Adapter suite for the ContentsService port + ComposedNotebookRuntime contents router (src/adapters/runtimes/composed.rs)",
    );
    for case in test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
