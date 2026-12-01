//! Adapter suite for `src/adapters/contexts/map.rs` (ADR 0004/0009):
//! `MapContext` over a plain capability map — hit, miss, reserved-prefix
//! refusal, args ignored.

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::contexts::map::MapContext;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::CTX_CELL;
use dyn_rt_jupyter_notebook_runtime::{
    CapabilityNotFound, Context, EntityMap, KernelDispatcherError, entity_map,
};
use dyn_rt_reflect::Reflect;
use dyn_rt_test_support::{TestReport, new_test_title};

struct Probe {
    value: Option<i64>,
    error: Option<KernelDispatcherError>,
}

struct ContextCase {
    test_title: Option<String>,
    run: fn() -> Probe,
    expect_value: Option<i64>,
    expect_capability_not_found: bool,
}

fn caps() -> EntityMap {
    entity_map! {
        "db.pool" => 7i64,
        "dom.element" => "div#chart".to_string(),
    }
}

#[test]
fn map_context_cases() {
    let test_data: Vec<ContextCase> = vec![
        ContextCase {
            test_title: Some("a stored capability is returned (cloned)".to_string()),
            run: || {
                let ctx = MapContext::new(caps());
                match block_on(ctx.get("db.pool", None)) {
                    Ok(v) => Probe {
                        value: v.reflect_scalar_i64(),
                        error: None,
                    },
                    Err(error) => Probe {
                        value: None,
                        error: Some(error),
                    },
                }
            },
            expect_value: Some(7),
            expect_capability_not_found: false,
        },
        ContextCase {
            test_title: Some("a miss is the standard CapabilityNotFound adapter error".to_string()),
            run: || {
                let ctx = MapContext::new(caps());
                match block_on(ctx.get("nope", None)) {
                    Ok(v) => Probe {
                        value: v.reflect_scalar_i64(),
                        error: None,
                    },
                    Err(error) => Probe {
                        value: None,
                        error: Some(error),
                    },
                }
            },
            expect_value: None,
            expect_capability_not_found: true,
        },
        ContextCase {
            test_title: Some("reserved dynrt:* keys are never answered by a plain map".to_string()),
            run: || {
                let ctx = MapContext::new(caps());
                match block_on(ctx.get(CTX_CELL, None)) {
                    Ok(v) => Probe {
                        value: v.reflect_scalar_i64(),
                        error: None,
                    },
                    Err(error) => Probe {
                        value: None,
                        error: Some(error),
                    },
                }
            },
            expect_value: None,
            expect_capability_not_found: true,
        },
        ContextCase {
            test_title: Some("args are accepted and ignored by the plain map".to_string()),
            run: || {
                let ctx = MapContext::new(caps());
                let args = entity_map! { "selector" => "#chart".to_string() };
                match block_on(ctx.get("dom.element", Some(&args))) {
                    Ok(v) => Probe {
                        value: v
                            .reflect_as_any()
                            .downcast_ref::<String>()
                            .map(|_| 1)
                            .or(v.reflect_scalar_i64()),
                        error: None,
                    },
                    Err(error) => Probe {
                        value: None,
                        error: Some(error),
                    },
                }
            },
            expect_value: Some(1),
            expect_capability_not_found: false,
        },
    ];

    let mut report = TestReport::new(
        "map_context_cases",
        "Adapter suite for src/adapters/contexts/map.rs: MapContext capability lookups",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title.clone());
        report.begin_case(title.clone());
        let probe = (case.run)();
        if probe.value != case.expect_value {
            report.fail_case(format!(
                "value: expected {:?}, got {:?}",
                case.expect_value, probe.value
            ));
        }
        let is_cnf = matches!(&probe.error, Some(KernelDispatcherError::Adapter(e)) if e.downcast_ref::<CapabilityNotFound>().is_some());
        if is_cnf != case.expect_capability_not_found {
            report.fail_case(format!(
                "capability_not_found: expected {}, got error {:?}",
                case.expect_capability_not_found, probe.error
            ));
        }
    }
    report.finish();
}

// keep EntityMap in scope for builders
#[allow(unused)]
fn _t(_: EntityMap) {}
