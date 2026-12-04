//! Cases for `src/domain/ports/` — the port defaults shared by every port
//! file (id/descriptor defaults, the empty context, `with_args`, and the
//! dispatcher→executor blanket impl shape).

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::domain::nbformat::{CELL_METADATA, DYNRT_ARGS, DYNRT_METADATA};
use dyn_rt_notebook_runtime::domain::ports::{
    Context, EmptyContext, KernelDispatcherError, SourceService, with_args,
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
            test_title: Some("SourceService/KernelDispatcher default id() is the type name; descriptor carries id+kind".to_string()),
            check: || {
                struct DummyLocator;
                #[dyn_rt_notebook_runtime::async_trait(?Send)]
                impl SourceService for DummyLocator {
                    async fn retrieve(&self, _reference: &EntityMap) -> Result<EntityMap, dyn_rt_notebook_runtime::domain::ports::SourceError> {
                        unimplemented!()
                    }
                }
                let loc = DummyLocator;
                if loc.id() != std::any::type_name::<DummyLocator>() {
                    return Some("default id should be the type name".to_string());
                }
                let desc = loc.descriptor();
                if desc.get_str("kind") != Some("source") {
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

// ---------------------------------------------------------------------------
// Streaming defaults (ADR 0011 amendment 10): a dispatcher that does NOT
// override `execute_events` streams exactly one Result event via the provided
// method; `NotebookRuntime::run_events` = locate + execute_cell_events.
// ---------------------------------------------------------------------------

#[test]
fn streaming_default_cases() {
    use dyn_rt_notebook_runtime::adapters::runtimes::testkit::{MockKernel, MockSource};
    use dyn_rt_notebook_runtime::adapters::runtimes::{ComposedNotebookRuntime, handler};
    use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
    use dyn_rt_notebook_runtime::domain::nbformat::{DYNRT_CONTRACT, DYNRT_FN};
    use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
    use dyn_rt_notebook_runtime::domain::{NotebookRuntime, box_reflect};
    use dyn_rt_reflect::entity_map;

    type Case = (Option<String>, fn() -> Option<String>);
    let test_data: Vec<Case> = vec![(
        Some(
            "provided execute_events (no override) emits exactly one Result event; run_events = locate + execute_cell_events"
                .to_string(),
        ),
        || {
            let mut source = MockSource::new();
            let mut dynrt = EntityMap::new();
            dynrt.insert(DYNRT_CONTRACT, box_reflect("fn".to_string()));
            dynrt.insert(DYNRT_FN, box_reflect("noop".to_string()));
            let mut metadata = EntityMap::new();
            metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
            source.add(
                "nb",
                "c1",
                entity_map! { "cell_type" => "code".to_string(), "metadata" => metadata },
            );
            let kernel = MockKernel::new()
                .with_handler("noop", handler(|_ctx, _args| Ok(entity_map! { "value" => 7i64 })));
            let rt = ComposedNotebookRuntime::with(source, kernel);
            let (sink, log) = CollectSink::new();
            let out = block_on(rt.run_events(
                &entity_map! { "notebook" => "nb".to_string(), "cell" => "c1".to_string() },
                &sink,
            ))
            .ok()?;
            if out.get_i64("value") != Some(7) {
                return Some("result wrong".to_string());
            }
            let events = log.borrow();
            if events.len() != 1 {
                return Some(format!("events = {}", events.len()));
            }
            match &events[0] {
                OutputEvent::Result { data } if data.get_i64("value") == Some(7) => None,
                other => Some(format!("event0 = {other:?}")),
            }
        },
    )];
    let mut report = TestReport::new(
        "streaming_default_cases",
        "provided streaming methods on the ports (src/domain/ports/{dispatcher,executor,runtime}.rs)",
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

// ---------------------------------------------------------------------------
// ADR 0011 amendment 11: the registry-like NotebookRuntime methods have
// NotImplemented default bodies on the port.
// ---------------------------------------------------------------------------

/// A minimal non-registry runtime: does NOT override the register_* methods.
/// Its dispatcher/executor is the DEFAULT `KernelRegistry` with one mock kernel.
struct StubRuntime {
    source: dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockSource,
    contents: dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockContents,
    kernels: dyn_rt_notebook_runtime::adapters::dispatchers::KernelRegistry,
}

#[dyn_rt_notebook_runtime::async_trait(?Send)]
impl dyn_rt_notebook_runtime::domain::NotebookRuntime for StubRuntime {
    fn source(&self) -> &dyn dyn_rt_notebook_runtime::domain::SourceService {
        &self.source
    }
    fn contents(&self) -> &dyn dyn_rt_notebook_runtime::domain::ContentsService {
        &self.contents
    }
    fn dispatcher(&self) -> &dyn dyn_rt_notebook_runtime::domain::KernelDispatcher {
        &self.kernels
    }
    fn cell_executor(&self) -> &dyn dyn_rt_notebook_runtime::domain::NotebookCellExecutor {
        &self.kernels
    }
    fn set_source(&mut self, _locator: Box<dyn dyn_rt_notebook_runtime::domain::SourceService>) {
        unimplemented!()
    }
    fn set_contents(&mut self, _c: Box<dyn dyn_rt_notebook_runtime::domain::ContentsService>) {
        unimplemented!()
    }
    fn set_dispatcher(&mut self, _d: Box<dyn dyn_rt_notebook_runtime::domain::KernelDispatcher>) {
        unimplemented!()
    }
    fn set_cell_executor(
        &mut self,
        _e: Box<dyn dyn_rt_notebook_runtime::domain::NotebookCellExecutor>,
    ) {
        unimplemented!()
    }
}

#[test]
fn optional_port_methods_default_to_not_implemented() {
    use dyn_rt_notebook_runtime::domain::NotebookRuntime;
    let mut rt = StubRuntime {
        source: dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockSource::new(),
        contents: dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockContents::new(),
        kernels: dyn_rt_notebook_runtime::adapters::dispatchers::KernelRegistry::with(
            std::rc::Rc::new(
                dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockKernel::new(),
            ),
        ),
    };
    let err = rt
        .register_source(Box::new(
            dyn_rt_notebook_runtime::adapters::runtimes::testkit::MockSource::new(),
        ))
        .expect_err("default register_source must error");
    assert!(
        err.to_string()
            .contains("operation not implemented: register_source"),
        "unexpected: {err}"
    );
    assert!(std::error::Error::source(&err).is_some());
    assert!(rt.list_kernels().is_err());
    assert!(rt.set_default_kernel("x").is_err());
}
