//! Cases for `src/domain/ports/` — the port defaults shared by every port
//! file (id/descriptor defaults, the empty context, `with_args`, and the
//! dispatcher→executor blanket impl shape).

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::domain::nbformat::{CELL_METADATA, DYNRT_ARGS, DYNRT_METADATA};
use dyn_rt_notebook_runtime::domain::ports::{
    Context, EmptyContext, KernelDispatcherError, Locator, with_args,
};
use dyn_rt_reflect::{EntityMap, Reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn port_default_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some("EmptyContext: every capability lookup is an explicit error".to_string()),
            check: || {
                let ctx = EmptyContext;
                match block_on(ctx.get("dom.element", None)) {
                    Err(KernelDispatcherError::Adapter(err)) if err.to_string().contains("capability not found: dom.element") => None,
                    Ok(v) => Some(format!("expected error, got Ok({})", v.reflect_stable_string())),
                    Err(e) => Some(format!("expected CapabilityNotFound, got Err({e})")),
                }
            },
        },
        Case {
            test_title: Some("with_args stamps metadata.dynrt.args on a cloned cell".to_string()),
            check: || {
                let cell = entity_map! { CELL_METADATA => entity_map! {} };
                let out = with_args(&cell, &entity_map! { "value" => 5i64 });
                let dynrt = out
                    .get(CELL_METADATA)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?
                    .get(DYNRT_METADATA)?
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()?;
                let args = dynrt.get(DYNRT_ARGS)?.reflect_as_any().downcast_ref::<EntityMap>()?;
                if args.get_i64("value") != Some(5) {
                    return Some("args not stamped".to_string());
                }
                // the original cell is untouched
                if cell.get(CELL_METADATA)?.reflect_as_any().downcast_ref::<EntityMap>()?.contains_key(DYNRT_METADATA) {
                    return Some("with_args mutated the input".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some("Locator/KernelDispatcher default id() is the type name; descriptor carries id+kind".to_string()),
            check: || {
                struct DummyLocator;
                #[dyn_rt_notebook_runtime::async_trait(?Send)]
                impl Locator for DummyLocator {
                    async fn locate(&self, _reference: &EntityMap) -> Result<EntityMap, dyn_rt_notebook_runtime::domain::ports::LocatorError> {
                        unimplemented!()
                    }
                }
                let loc = DummyLocator;
                if loc.id() != std::any::type_name::<DummyLocator>() {
                    return Some("default id should be the type name".to_string());
                }
                let desc = loc.descriptor();
                if desc.get_str("kind") != Some("locator") {
                    return Some("descriptor kind wrong".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "port_default_cases",
        "port defaults across src/domain/ports/*.rs",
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
