//! Adapter suite for `src/adapters/sources/cell_ref.rs` (ADR 0004/0009): the
//! `CellRefSource` — the generic inline-`cell` source. It serves ONLY the
//! `cell` scheme (any other scheme is `UnsupportedReference`; `fn` references
//! belong to the fn source of the backend crate, routed by the registry), and
//! stamps the routing hints into the resolved cell's `metadata.dynrt`.

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::keys::{REF_KERNELS, REF_SCHEME, REF_SOURCES, SCHEME_CELL};
use dyn_rt_notebook_runtime::adapters::sources::cell_ref::{
    CELL_REF_ID, CellRefSource, REF_CELL_INLINE,
};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_ID, CELL_METADATA, CELL_SOURCE, CELL_TYPE, DYNRT_KERNELS, DYNRT_METADATA, DYNRT_SOURCES,
};
use dyn_rt_notebook_runtime::domain::{EntityMap, SourceService};
use dyn_rt_notebook_runtime::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

fn inline_cell() -> EntityMap {
    entity_map! {
        CELL_TYPE => "code".to_string(),
        CELL_ID => "inline-1".to_string(),
        CELL_SOURCE => "x".to_string(),
    }
}

fn dynrt_of(cell: &EntityMap) -> Option<EntityMap> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>().cloned())
        .and_then(|m| m.get(DYNRT_METADATA).map(|d| d.reflect_clone()))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>().cloned())
}

fn str_vec_of(dynrt: Option<&EntityMap>, key: &str) -> Vec<String> {
    dynrt
        .and_then(|d| d.get(key))
        .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
        .cloned()
        .unwrap_or_default()
}

#[derive(Default)]
struct Probe {
    error: Option<String>,
    cell_id: Option<String>,
    sources_hint: Vec<String>,
    kernels_hint: Vec<String>,
    descriptor_id: Option<String>,
    descriptor_schemes: Vec<String>,
}

#[derive(Default)]
struct Expected {
    error_contains: Option<String>,
    cell_id: Option<String>,
    sources_hint: Option<Vec<String>>,
    kernels_hint: Option<Vec<String>>,
    descriptor_id: Option<String>,
    descriptor_schemes: Option<Vec<String>>,
}

struct Case {
    test_title: Option<String>,
    run: fn() -> Probe,
    expected: Expected,
}

fn check(report: &mut TestReport, probe: &Probe, want: &Expected) {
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
    if let Some(w) = &want.cell_id {
        if probe.cell_id.as_deref() != Some(w) {
            report.fail_case(format!("cell_id: expected {w:?}, got {:?}", probe.cell_id));
        }
    }
    if let Some(w) = &want.sources_hint {
        if &probe.sources_hint != w {
            report.fail_case(format!(
                "sources_hint: expected {w:?}, got {:?}",
                probe.sources_hint
            ));
        }
    }
    if let Some(w) = &want.kernels_hint {
        if &probe.kernels_hint != w {
            report.fail_case(format!(
                "kernels_hint: expected {w:?}, got {:?}",
                probe.kernels_hint
            ));
        }
    }
    if let Some(w) = &want.descriptor_id {
        if probe.descriptor_id.as_deref() != Some(w) {
            report.fail_case(format!(
                "descriptor_id: expected {w:?}, got {:?}",
                probe.descriptor_id
            ));
        }
    }
    if let Some(w) = &want.descriptor_schemes {
        if &probe.descriptor_schemes != w {
            report.fail_case(format!(
                "descriptor_schemes: expected {w:?}, got {:?}",
                probe.descriptor_schemes
            ));
        }
    }
}

#[test]
fn cell_ref_source_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "scheme \"cell\" resolves the inline cell and stamps the routing hints into metadata.dynrt"
                    .to_string(),
            ),
            run: || {
                let source = CellRefSource::new();
                let reference = entity_map! {
                    REF_SCHEME => SCHEME_CELL.to_string(),
                    REF_CELL_INLINE => inline_cell(),
                    REF_SOURCES => vec!["cell-ref".to_string()],
                    REF_KERNELS => vec!["fn".to_string()],
                };
                match block_on(source.retrieve(&reference)) {
                    Ok(cell) => {
                        let dynrt = dynrt_of(&cell);
                        Probe {
                            cell_id: cell.get_str(CELL_ID).map(|s| s.to_string()),
                            sources_hint: str_vec_of(dynrt.as_ref(), DYNRT_SOURCES),
                            kernels_hint: str_vec_of(dynrt.as_ref(), DYNRT_KERNELS),
                            ..Probe::default()
                        }
                    }
                    Err(err) => Probe {
                        error: Some(err.to_string()),
                        ..Probe::default()
                    },
                }
            },
            expected: Expected {
                cell_id: Some("inline-1".to_string()),
                sources_hint: Some(vec!["cell-ref".to_string()]),
                kernels_hint: Some(vec!["fn".to_string()]),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "no scheme defaults to \"cell\"; a missing 'cell' prop is UnsupportedReference".to_string(),
            ),
            run: || {
                let source = CellRefSource::new();
                let err = block_on(source.retrieve(&entity_map! {}))
                    .err()
                    .map(|e| e.to_string());
                Probe {
                    error: err,
                    ..Probe::default()
                }
            },
            expected: Expected {
                error_contains: Some("cell reference missing 'cell' entity".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some(
                "any other scheme (e.g. \"fn\") is UnsupportedReference — the registry routes it to the fn source instead"
                    .to_string(),
            ),
            run: || {
                let source = CellRefSource::new();
                let err = block_on(source.retrieve(&entity_map! {
                    REF_SCHEME => "fn".to_string(),
                    "fn" => "add".to_string(),
                }))
                .err()
                .map(|e| e.to_string());
                Probe {
                    error: err,
                    ..Probe::default()
                }
            },
            expected: Expected {
                error_contains: Some("does not serve scheme \"fn\"".to_string()),
                ..Expected::default()
            },
        },
        Case {
            test_title: Some("descriptor: id \"cell-ref\", kind \"source\", schemes [\"cell\"]".to_string()),
            run: || {
                let source = CellRefSource::new();
                let descriptor = source.descriptor();
                Probe {
                    descriptor_id: descriptor.get_str("id").map(|s| s.to_string()),
                    descriptor_schemes: descriptor
                        .get("schemes")
                        .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
                        .cloned()
                        .unwrap_or_default(),
                    ..Probe::default()
                }
            },
            expected: Expected {
                descriptor_id: Some(CELL_REF_ID.to_string()),
                descriptor_schemes: Some(vec!["cell".to_string()]),
                ..Expected::default()
            },
        },
    ];

    let mut report = TestReport::new(
        "cell_ref_source_cases",
        "Adapter suite for src/adapters/sources/cell_ref.rs: the CellRefSource (inline-cell source)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title);
        let probe = (case.run)();
        check(&mut report, &probe, &case.expected);
    }
    report.finish();
}
