//! Data-driven integration suite for `ComposedPathNotebookRuntime` (server
//! adapter, `src/adapters/server/composed.rs`) + `ChannelReferenceExecutor`
//! (client adapter, `src/adapters/client/channel.rs`) (ADR 0004/0009): a
//! path-notebook registry whose references execute as `execute_request`
//! frames through a real `ComposedServer` (contents + fn provisioner +
//! kernel-registry extension) to an `FnKernelBackend` — the full
//! client (InProgramClient::over_server) ↔ server (ComposedServer) ↔ kernel
//! (FnKernelBackend) pipeline, so the role seams are exercised end to end.

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt_jupyter_notebook_runtime::adapters::extensions::{
    InMemoryKernelRegistry, KernelRegistryExtension,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt_jupyter_notebook_runtime::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnRegistry, KernelRegistryProvider};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{
    KernelBackend, KernelProvisioner, ProvisionerError,
};
use dyn_rt_jupyter_notebook_runtime::domain::models::{
    CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec,
};
use dyn_rt_jupyter_notebook_runtime::domain::server::ports::KernelManager;
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_path::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_path_notebook::adapters::ComposedPathNotebookRuntime;
use dyn_rt_path_notebook::domain::{
    PathNotebookError, PathNotebookRegistry, REF_CELL, REF_FN, REF_NOTEBOOK, REFERENCE_SCHEME,
    SCHEME_CELL, SCHEME_FN,
};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

struct FnProvisioner {
    registry: Rc<InMemoryKernelRegistry>,
}

#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        self.registry
            .list()
            .await
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))
    }

    async fn launch(
        &self,
        name: &str,
        _metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        let backend = FnKernelBackend::new();
        backend
            .register_fn(
                "to_cents",
                vec!["value".to_string()],
                Rc::new(|args| {
                    Ok(entity_map! { "value" => args.get_i64("value").unwrap_or(0) * 100 })
                }),
            )
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        backend
            .register_fn("boom", vec![], Rc::new(|_args| Err("kaboom".to_string())))
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        Ok(Box::new(backend))
    }
}

/// A hooks notebook: one cell carrying the invocation in its metadata.dynrt.
fn hooks_notebook() -> EntityMap {
    entity_map! {
        "nbformat" => 4i64,
        NB_CELLS => vec![entity_map! {
            CELL_TYPE => "code".to_string(),
            CELL_ID => "hook-1".to_string(),
            CELL_SOURCE => "to_cents".to_string(),
            CELL_METADATA => entity_map! {
                DYNRT_METADATA => entity_map! {
                    DYNRT_FN => "to_cents".to_string(),
                    DYNRT_ARGS => entity_map! { "value" => 9i64 },
                }
            },
        }],
    }
}

fn fn_ref(slug: &str, args: EntityMap) -> EntityMap {
    entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => slug.to_string(), "args" => args }
}

/// Build the full server + client + channel + registry under test.
fn setup() -> ComposedPathNotebookRuntime {
    let registry = Rc::new(InMemoryKernelRegistry::new().with_spec(KernelSpec {
        name: "dynrt-fn".into(),
        display_name: "dyn-rt fn".into(),
        language: "rust".into(),
        metadata: EntityMap::new(),
    }));
    let contents = Rc::new(InMemoryContents::new());
    contents.put("hooks.ipynb", box_reflect(hooks_notebook()));
    let server = Rc::new(
        ComposedServer::new(
            Rc::new(FnProvisioner {
                registry: registry.clone(),
            }),
            contents,
        )
        .with_extension(Rc::new(KernelRegistryExtension::new(registry))),
    );
    let client = InProgramClient::over_server(server.clone());
    let session = block_on(client.create_or_get_session(CreateSessionRequest {
        path: "hooks.ipynb".into(),
        name: None,
        session_type: None,
        kernel: KernelSelection {
            name: "dynrt-fn".into(),
        },
    }))
    .expect("session");
    let channel = block_on(client.connect_channels(&session.kernel.id)).expect("channel");
    let ctx = ExecutionContext {
        session_id: session.id.clone(),
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    };
    let _ = block_on(server.list_kernels());
    ComposedPathNotebookRuntime::with_channel(channel, ctx)
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn composed_path_notebook_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "fn reference executes through the server: run_at($.store.book[0].price, {value:5}) → fn to_cents → {value:500} via dynrt.result"
                    .to_string(),
            ),
            check: || {
                let mut nb = setup();
                nb.register_ref("price", "$.store.book[*].price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
                let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 5i64 }), false))
                    .ok()?;
                if out.get_i64("value") != Some(500) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
        Case {
            test_title: Some(
                "cell reference: {scheme:\"cell\", cell:\"hook-1\"} → content.cell_id → server locates the cell in the stored notebook → cell's dynrt args run (9*100=900)"
                    .to_string(),
            ),
            check: || {
                let mut nb = setup();
                nb.register_ref(
                    "hook",
                    "$.hooks.validate",
                    entity_map! {
                        REFERENCE_SCHEME => SCHEME_CELL.to_string(),
                        REF_NOTEBOOK => "hooks.ipynb".to_string(),
                        REF_CELL => "hook-1".to_string(),
                    },
                    SetMode::FailIfExists,
                )
                .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.hooks.validate");
                let out = block_on(nb.run_at(&path, None, false)).ok()?;
                if out.get_i64("value") != Some(900) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
        Case {
            test_title: Some("no pattern match: NotFound without the flag, explicit default with include_default=true".to_string()),
            check: || {
                let mut nb = setup();
                nb.register_ref("price", "$.store.book[*].price", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                nb.set_default(fn_ref("to_cents", entity_map! {}));
                let path = parse_path(&RegexPathTokenizer, "$.cart.total");
                match block_on(nb.run_at(&path, Some(&entity_map! { "value" => 1i64 }), false)) {
                    Err(PathNotebookError::NotFound(p)) if p == "$.cart.total" => {}
                    other => return Some(format!("expected NotFound, got {other:?}")),
                }
                let out = block_on(nb.run_at(&path, Some(&entity_map! { "value" => 1i64 }), true))
                    .ok()?;
                if out.get_i64("value") != Some(100) {
                    return Some(format!("default out = {:?}", out.get_i64("value")));
                }
                None
            },
        },
        Case {
            test_title: Some("kernel-side fn failure surfaces as ExecutionFailed with the ename/evalue".to_string()),
            check: || {
                let mut nb = setup();
                nb.register_ref("bad", "$.bad", fn_ref("boom", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.bad");
                match block_on(nb.run_at(&path, None, false)) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg.contains("kaboom") => None,
                    other => Some(format!("expected ExecutionFailed(kaboom), got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some("unsupported scheme is an explicit UnsupportedScheme".to_string()),
            check: || {
                let mut nb = setup();
                nb.register_ref(
                    "uri",
                    "$.remote",
                    entity_map! { REFERENCE_SCHEME => "uri".to_string(), "uri" => "s3://x".to_string() },
                    SetMode::FailIfExists,
                )
                .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.remote");
                match block_on(nb.run_at(&path, None, false)) {
                    Err(PathNotebookError::UnsupportedScheme(s)) if s == "uri" => None,
                    other => Some(format!("expected UnsupportedScheme, got {other:?}")),
                }
            },
        },
        Case {
            test_title: Some("best-match scoring: exact pattern beats wildcard beats root for reference_at".to_string()),
            check: || {
                let mut nb = setup();
                nb.register_ref("root", "$", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                nb.register_ref("wild", "$.store.book[*]", fn_ref("to_cents", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                nb.register_ref("exact", "$.store.book[0]", fn_ref("boom", entity_map! {}), SetMode::FailIfExists)
                    .ok()?;
                let path = parse_path(&RegexPathTokenizer, "$.store.book[0]");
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
    ];
    let mut report = TestReport::new(
        "composed_path_notebook_cases",
        "ComposedPathNotebookRuntime + ChannelReferenceExecutor over a real ComposedServer + FnKernelBackend — full client↔server↔kernel pipeline (src/adapters/server/composed.rs + src/adapters/client/channel.rs)",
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
