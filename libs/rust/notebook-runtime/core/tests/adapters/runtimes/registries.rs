//! Adapter suite for the DEFAULT REGISTRIES (ADR 0011 amendment 19):
//! `SourceRegistry` (`src/adapters/sources/registry.rs`), `KernelRegistry`
//! (`src/adapters/dispatchers/registry.rs`), `ContentsRegistry` +
//! `ProxyContents` (`src/adapters/contents/`). These are the searchable
//! registries the one default runtime composes; backend crates supply only
//! leaf ports (`SourceService`, `ContentsService`, `Kernel`).

use std::rc::Rc;

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::contents::{ContentsRegistry, ProxyContents};
use dyn_rt_notebook_runtime::adapters::dispatchers::KernelRegistry;
use dyn_rt_notebook_runtime::adapters::keys::{REF_SCHEME, REF_SOURCES};
use dyn_rt_notebook_runtime::adapters::runtimes::testkit::{MockKernel, MockSource, handler};
use dyn_rt_notebook_runtime::adapters::sources::{CellRefSource, SourceRegistry};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_KERNEL, DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::domain::{
    ContentsService, EntityMap, KernelDispatcher, SourceService, box_reflect, kernel_id_of,
};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

fn cell(id: &str) -> EntityMap {
    entity_map! {
        CELL_TYPE => "code".to_string(),
        CELL_ID => id.to_string(),
        CELL_SOURCE => "".to_string(),
    }
}

#[derive(Default)]
struct Probe {
    picked_source: Option<String>,
    source_stamp: Option<String>,
    picked_kernel: Option<String>,
    retrieve_cell_id: Option<String>,
    prepared_kernel: Option<String>,
    run_value: Option<i64>,
    list_len: Option<usize>,
    error: Option<String>,
    crud_error: Option<String>,
}

#[derive(Default)]
struct Expected {
    picked_source: Option<String>,
    source_stamp: Option<String>,
    picked_kernel: Option<String>,
    retrieve_cell_id: Option<String>,
    prepared_kernel: Option<String>,
    run_value: Option<i64>,
    list_len: Option<usize>,
    error_contains: Option<String>,
    crud_error_contains: Option<String>,
}

struct Case {
    test_title: Option<String>,
    run: Box<dyn FnOnce() -> Probe>,
    expected: Expected,
}

fn check(report: &mut TestReport, probe: &Probe, want: &Expected) {
    if let Some(w) = &want.picked_source {
        if probe.picked_source.as_deref() != Some(w) {
            report.fail_case(format!(
                "picked_source: expected {w:?}, got {:?}",
                probe.picked_source
            ));
        }
    }
    if let Some(w) = &want.source_stamp {
        if probe.source_stamp.as_deref() != Some(w) {
            report.fail_case(format!(
                "source_stamp: expected {w:?}, got {:?}",
                probe.source_stamp
            ));
        }
    }
    if let Some(w) = &want.picked_kernel {
        if probe.picked_kernel.as_deref() != Some(w) {
            report.fail_case(format!(
                "picked_kernel: expected {w:?}, got {:?}",
                probe.picked_kernel
            ));
        }
    }
    if let Some(w) = &want.retrieve_cell_id {
        if probe.retrieve_cell_id.as_deref() != Some(w) {
            report.fail_case(format!(
                "retrieve_cell_id: expected {w:?}, got {:?}",
                probe.retrieve_cell_id
            ));
        }
    }
    if let Some(w) = &want.prepared_kernel {
        if probe.prepared_kernel.as_deref() != Some(w) {
            report.fail_case(format!(
                "prepared_kernel: expected {w:?}, got {:?}",
                probe.prepared_kernel
            ));
        }
    }
    if let Some(w) = want.run_value {
        if probe.run_value != Some(w) {
            report.fail_case(format!(
                "run_value: expected {w}, got {:?}",
                probe.run_value
            ));
        }
    }
    if let Some(w) = want.list_len {
        if probe.list_len != Some(w) {
            report.fail_case(format!("list_len: expected {w}, got {:?}", probe.list_len));
        }
    }
    match (&probe.error, &want.error_contains) {
        (Some(err), Some(w)) => {
            if !err.contains(w.as_str()) {
                report.fail_case(format!("error: expected to contain {w:?}, got {err}"));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected error: {err}")),
        (None, Some(w)) => report.fail_case(format!("expected error containing {w:?}, got Ok")),
        (None, None) => {}
    }
    match (&probe.crud_error, &want.crud_error_contains) {
        (Some(err), Some(w)) => {
            if !err.contains(w.as_str()) {
                report.fail_case(format!("crud_error: expected to contain {w:?}, got {err}"));
            }
        }
        (Some(err), None) => report.fail_case(format!("unexpected crud_error: {err}")),
        (None, Some(w)) => {
            report.fail_case(format!("expected crud_error containing {w:?}, got Ok"))
        }
        (None, None) => {}
    }
}

#[test]
fn default_registries_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "SourceRegistry picks by ordered id hints, then scheme, then default; retrieve stamps metadata.dynrt.source"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut mock = MockSource::new();
                mock.add("nb", "c1", cell("c1"));
                let registry = SourceRegistry::new();
                registry.register(Box::new(CellRefSource::new()));
                registry.register_default(Box::new(mock));
                // hint wins over scheme/default
                let (id, _) = registry
                    .pick(&entity_map! { REF_SOURCES => vec!["cell-ref".to_string()], REF_SCHEME => "cell".to_string() })
                    .unwrap();
                let picked_hint = id;
                // scheme match when no hint
                let (id, _) = registry.pick(&entity_map! { REF_SCHEME => "cell".to_string() }).unwrap();
                let picked_scheme = id;
                // default when nothing matches
                let (id, _) = registry.pick(&entity_map! {}).unwrap();
                let picked_default = id;
                // retrieve routes + stamps
                let retrieved = block_on(SourceService::retrieve(
                    &registry,
                    &entity_map! { "notebook" => "nb".to_string(), "cell" => "c1".to_string() },
                ));
                match retrieved {
                    Ok(cell) => {
                        let source_stamp = cell
                            .get(CELL_METADATA)
                            .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>().cloned())
                            .and_then(|m| m.get(DYNRT_METADATA).map(|d| d.reflect_clone()))
                            .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>().cloned())
                            .and_then(|d| d.get_str("source").map(|s| s.to_string()));
                        Probe {
                            picked_source: Some(format!("{picked_hint}/{picked_scheme}/{picked_default}")),
                            source_stamp,
                            retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                            ..Probe::default()
                        }
                    }
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                picked_source: Some("cell-ref/cell-ref/mock".to_string()),
                source_stamp: Some("mock".to_string()),
                retrieve_cell_id: Some("c1".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "KernelRegistry prepares by picking the kernel (hints, then default) and stamps the resolved id; execute delegates; an unregistered hint is NotFound"
                    .to_string(),
            ),
            run: Box::new(|| {
                let kernel = MockKernel::new().with_handler(
                    "add",
                    handler(|_ctx, args| {
                        Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
                    }),
                );
                let registry = KernelRegistry::with(Rc::new(kernel));
                // prepare: no hints -> default kernel, resolved id stamped
                let mut c = cell("c9");
                let mut metadata = EntityMap::new();
                metadata.insert(DYNRT_METADATA, box_reflect(entity_map! { "contract" => "fn".to_string(), "fn" => "add".to_string(), "args" => entity_map! {} }));
                c.insert(CELL_METADATA, box_reflect(metadata));
                let prepared = block_on(KernelDispatcher::prepare(&registry, &c)).unwrap();
                let prepared_kernel = kernel_id_of(&prepared.cell).map(|s| s.to_string());
                let result = block_on(KernelDispatcher::execute(&registry, &prepared.cell, prepared.context.as_ref())).unwrap();
                // hint naming an unregistered kernel is an explicit failure
                let mut bad = cell("c10");
                let mut metadata = EntityMap::new();
                metadata.insert(DYNRT_METADATA, box_reflect(entity_map! { DYNRT_KERNEL => "nope".to_string() }));
                bad.insert(CELL_METADATA, box_reflect(metadata));
                let err = block_on(KernelDispatcher::prepare(&registry, &bad))
                    .err()
                    .map(|e| e.to_string());
                Probe {
                    prepared_kernel,
                    run_value: result.get_i64("value"),
                    error: err,
                    ..Probe::default()
                }
            }),
            expected: Expected {
                prepared_kernel: Some("mock".to_string()),
                error_contains: Some("not registered".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "ProxyContents is the dumb default: retrieve proxies to the source registry; save is NotImplemented"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut mock = MockSource::new();
                mock.add("nb", "c1", cell("c1"));
                let sources = Rc::new(SourceRegistry::with(Box::new(mock)));
                let proxy = ProxyContents::new(sources);
                let retrieved = block_on(ContentsService::retrieve(
                    &proxy,
                    &entity_map! { "notebook" => "nb".to_string(), "cell" => "c1".to_string() },
                ));
                let crud = block_on(ContentsService::save(
                    &proxy,
                    &entity_map! { "id" => "x".to_string() },
                    &cell("x"),
                ))
                .err()
                .map(|e| e.to_string());
                match retrieved {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        crud_error: crud,
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        crud_error: crud,
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("c1".to_string()),
                crud_error_contains: Some("not implemented".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "ContentsRegistry with no contents registered behaves as the proxy (source fallback) and lists nothing"
                    .to_string(),
            ),
            run: Box::new(|| {
                let mut mock = MockSource::new();
                mock.add("nb", "c2", cell("c2"));
                let sources = Rc::new(SourceRegistry::with(Box::new(mock)));
                let registry = ContentsRegistry::new(sources);
                let retrieved = block_on(ContentsService::retrieve(
                    &registry,
                    &entity_map! { "notebook" => "nb".to_string(), "cell" => "c2".to_string() },
                ));
                let listed = block_on(ContentsService::list(&registry)).unwrap();
                match retrieved {
                    Ok(cell) => Probe {
                        retrieve_cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                        list_len: Some(listed.len()),
                        ..Probe::default()
                    },
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        list_len: Some(listed.len()),
                        ..Probe::default()
                    },
                }
            }),
            expected: Expected {
                retrieve_cell_id: Some("c2".to_string()),
                list_len: Some(0),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "default_registries_cases",
        "Adapter suite for the default registries: SourceRegistry / KernelRegistry / ContentsRegistry / ProxyContents (ADR 0011 amd 19)",
    );
    for case in test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
