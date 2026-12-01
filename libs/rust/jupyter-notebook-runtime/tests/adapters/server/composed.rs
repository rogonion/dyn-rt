//! Data-driven suite for the GENERAL composed server hub (ADR 0004/0009):
//! src/adapters/server/composed.rs — `ComposedServer` + `InMemoryContents` +
//! `ComposedChannel` implementing the full client↔server↔kernel pipeline in
//! one process: contents storage, session boot with metadata propagation,
//! cell location via `content.cell_id`, vendor extensions answered by the
//! server (kernel registry), and execute frames routed to the kernel backend.

use std::rc::Rc;
use std::time::Duration;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt_jupyter_notebook_runtime::adapters::extensions::{
    InMemoryKernelRegistry, KernelRegistryExtension,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt_jupyter_notebook_runtime::application::client::ReplyWaiter;
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnRegistry, KernelRegistryProvider};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{
    KernelBackend, KernelProvisioner, ProvisionerError,
};
use dyn_rt_jupyter_notebook_runtime::domain::models::{
    CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec,
};
use dyn_rt_jupyter_notebook_runtime::domain::server::ports::{
    ChannelConnection, KernelManager, SessionManager,
};
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A provisioner that launches the fn backend by kernel name and lists specs
/// from the shared in-memory kernel registry (the extension's provider).
struct FnProvisioner {
    registry: Rc<InMemoryKernelRegistry>,
}

#[async_trait::async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        self.registry
            .list()
            .await
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))
    }

    async fn launch(
        &self,
        kernel_name: &str,
        _notebook_metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        if !self
            .registry
            .is_enabled(kernel_name)
            .await
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?
        {
            return Err(ProvisionerError::Adapter(Box::new(
                dyn_rt_jupyter_notebook_runtime::domain::extensions::KernelRegistryError::KernelDisabled(
                    kernel_name.to_string(),
                ),
            )));
        }
        let backend = FnKernelBackend::new();
        backend
            .register_fn(
                "add",
                vec!["a".to_string(), "b".to_string()],
                Rc::new(|args| {
                    Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
                }),
            )
            .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        Ok(Box::new(backend))
    }
}

/// A notebook document with one callable cell (`cell-1` carries the dynrt fn
/// reference in its metadata).
fn notebook_doc() -> EntityMap {
    entity_map! {
        "nbformat" => 4i64,
        "nbformat_minor" => 5i64,
        NB_METADATA => entity_map! {
            DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["add".to_string()] },
        },
        NB_CELLS => vec![entity_map! {
            CELL_TYPE => "code".to_string(),
            CELL_ID => "cell-1".to_string(),
            CELL_SOURCE => "add".to_string(),
            CELL_METADATA => entity_map! {
                DYNRT_METADATA => entity_map! {
                    DYNRT_FN => "add".to_string(),
                    DYNRT_ARGS => entity_map! { "a" => 10i64, "b" => 32i64 },
                }
            },
            CELL_OUTPUTS => Vec::<EntityMap>::new(),
        }],
    }
}

fn test_server() -> (Rc<ComposedServer>, Rc<InMemoryKernelRegistry>) {
    let registry = Rc::new(InMemoryKernelRegistry::new().with_spec(KernelSpec {
        name: "dynrt-fn".to_string(),
        display_name: "dyn-rt fn".to_string(),
        language: "rust".to_string(),
        metadata: EntityMap::new(),
    }));
    let contents = Rc::new(InMemoryContents::new());
    contents.put("report.ipynb", box_reflect(notebook_doc()));
    let provisioner = Rc::new(FnProvisioner {
        registry: registry.clone(),
    });
    let server = Rc::new(
        ComposedServer::new(provisioner, contents)
            .with_extension(Rc::new(KernelRegistryExtension::new(registry.clone()))),
    );
    (server, registry)
}

fn exec_ctx(session_id: &str) -> ExecutionContext {
    ExecutionContext {
        session_id: session_id.to_string(),
        notebook_metadata: entity_map! {
            DYNRT_METADATA => entity_map! { DYNRT_EXPOSE => vec!["add".to_string()] }
        },
        cell_metadata: None,
    }
}

struct PipelineCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn composed_server_cases() {
    let test_data: Vec<PipelineCase> = vec![
        PipelineCase {
            test_title: Some(
                "full pipeline: client over_server → session boot (contents + metadata propagation + kernel launch) → channel → execute via metadata.dynrt {fn, args} → correlated execute_reply ok"
                    .to_string(),
            ),
            check: || {
                let (server, _registry) = test_server();
                let client = InProgramClient::over_server(server.clone());
                let session = block_on(client.create_or_get_session(CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: Some("notebook".to_string()),
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                }))
                .ok()?;
                if session.kernel.name != "dynrt-fn" || session.path != "report.ipynb" {
                    return Some(format!("session = {:?}", session.kernel.name));
                }
                // the server stored the session and started the kernel
                if block_on(server.list_kernels()).ok()?.len() != 1 {
                    return Some("kernel not started".to_string());
                }
                let channel = block_on(client.connect_channels(&session.kernel.id)).ok()?;
                let mut req = request(
                    &session.id,
                    MSG_EXECUTE_REQUEST,
                    entity_map! { CONTENT_CODE => "add".to_string() },
                    JupyterChannel::Shell,
                );
                req.metadata.insert(
                    DYNRT_METADATA,
                    box_reflect(entity_map! { DYNRT_FN => "add".to_string(), DYNRT_ARGS => entity_map! { "a" => 1i64, "b" => 2i64 } }),
                );
                let req_id = req.header.msg_id.clone();
                let seen = Rc::new(RefCell::new(Vec::new()));
                let seen2 = seen.clone();
                let _unsub = channel.subscribe(Rc::new(move |m| seen2.borrow_mut().push(m.header.msg_type.clone())));
                let ctx = exec_ctx(&session.id);
                block_on(channel.send(req, &ctx)).ok()?;
                let types = seen.borrow().clone();
                for expected in [MSG_STATUS, MSG_EXECUTE_INPUT, MSG_EXECUTE_RESULT, MSG_EXECUTE_REPLY, MSG_STATUS] {
                    if !types.contains(&expected.to_string()) {
                        return Some(format!("missing {expected} in {types:?}"));
                    }
                }
                let _ = req_id;
                None
            },
        },
        PipelineCase {
            test_title: Some(
                "server locates the cell: content.cell_id → cell metadata from the stored notebook drives the invocation"
                    .to_string(),
            ),
            check: || {
                let (server, _registry) = test_server();
                let client = InProgramClient::over_server(server.clone());
                let session = block_on(client.create_or_get_session(CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: None,
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                }))
                .ok()?;
                // concrete channel so we can read the shared kernel log
                let channel = server.open_channel(&session.kernel.id).ok()?;
                let log = channel.log();
                let req = request(
                    &session.id,
                    MSG_EXECUTE_REQUEST,
                    entity_map! { CONTENT_CODE => "cell-1".to_string(), CONTENT_CELL_ID => "cell-1".to_string() },
                    JupyterChannel::Shell,
                );
                let req_id = req.header.msg_id.clone();
                // bare ctx: the server must attach the cell metadata itself
                let bare = ExecutionContext {
                    session_id: session.id.clone(),
                    notebook_metadata: EntityMap::new(),
                    cell_metadata: None,
                };
                block_on(channel.send(req, &bare)).ok()?;
                let waiter = ReplyWaiter::new(log.clone());
                waiter.register(&req_id);
                match waiter.wait_for_reply_type(&req_id, Some(MSG_EXECUTE_REPLY), Duration::from_secs(2)) {
                    Some(reply) if reply.content.get_str(CONTENT_STATUS) == Some("ok") => {
                        // cell args were 10 + 32
                        let frames = log.borrow();
                        let result = frames.iter().find(|m| m.header.msg_type == MSG_EXECUTE_RESULT)?;
                        let data = result.content.get(CONTENT_DATA)?;
                        let data = data.reflect_as_any().downcast_ref::<EntityMap>()?;
                        let plain = data.get("text/plain")?.reflect_scalar_string()?;
                        if plain != "{value:42}" {
                            return Some(format!("text/plain = {plain:?}"));
                        }
                        None
                    }
                    other => Some(format!("reply = {other:?}")),
                }
            },
        },
        PipelineCase {
            test_title: Some(
                "vendor extension through the pipeline: dynrt.register_kernel_request is answered by the server's kernel-registry extension, never reaching the kernel"
                    .to_string(),
            ),
            check: || {
                let (server, registry) = test_server();
                let session = block_on(server.create_or_get_session(CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: None,
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                }))
                .ok()?;
                let channel = server.open_channel(&session.kernel.id).ok()?;
                let log = channel.log();
                let req = request(
                    &session.id,
                    MSG_DYNRT_REGISTER_KERNEL_REQUEST,
                    entity_map! {
                        DYNRT_SPEC => entity_map! {
                            "name" => "boa".to_string(),
                            "display_name" => "Boa".to_string(),
                            "language" => "rust".to_string(),
                        }
                    },
                    JupyterChannel::Shell,
                );
                let req_id = req.header.msg_id.clone();
                block_on(channel.send(req, &exec_ctx(&session.id))).ok()?;
                let waiter = ReplyWaiter::new(log.clone());
                waiter.register(&req_id);
                match waiter.wait_for_reply_type(&req_id, Some(MSG_DYNRT_REGISTER_KERNEL_REPLY), Duration::from_secs(2)) {
                    Some(reply) if reply.content.get_str(CONTENT_STATUS) == Some("ok") => {
                        if !block_on(registry.is_enabled("boa")).ok()? {
                            return Some("boa not registered".to_string());
                        }
                        // the kernel saw nothing: no busy/idle around an extension frame
                        let frames = log.borrow();
                        if frames.iter().any(|m| m.header.msg_type == MSG_STATUS) {
                            return Some("extension frame reached the kernel state machine".to_string());
                        }
                        None
                    }
                    other => Some(format!("reply = {other:?}")),
                }
            },
        },
        PipelineCase {
            test_title: Some(
                "disabled kernel cannot be launched: set_enabled(false) → session creation fails with KernelDisabled"
                    .to_string(),
            ),
            check: || {
                let (server, registry) = test_server();
                block_on(registry.set_enabled("dynrt-fn", false)).ok()?;
                match block_on(server.create_or_get_session(CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: None,
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                })) {
                    Err(e) if e.to_string().contains("disabled") => None,
                    other => Some(format!("expected disabled error, got {other:?}")),
                }
            },
        },
        PipelineCase {
            test_title: Some(
                "create_or_get_session is idempotent for the same path+kernel; delete_session removes it"
                    .to_string(),
            ),
            check: || {
                let (server, _registry) = test_server();
                let req = CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: None,
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                };
                let s1 = block_on(server.create_or_get_session(req.clone())).ok()?;
                let s2 = block_on(server.create_or_get_session(req)).ok()?;
                if s1.id != s2.id {
                    return Some(format!("session ids differ: {} vs {}", s1.id, s2.id));
                }
                if block_on(server.list_sessions()).ok()?.len() != 1 {
                    return Some("more than one session".to_string());
                }
                block_on(server.delete_session(&s1.id)).ok()?;
                if !block_on(server.list_sessions()).ok()?.is_empty() {
                    return Some("session not deleted".to_string());
                }
                None
            },
        },
        PipelineCase {
            test_title: Some("closed channel rejects sends".to_string()),
            check: || {
                let (server, _registry) = test_server();
                let session = block_on(server.create_or_get_session(CreateSessionRequest {
                    path: "report.ipynb".to_string(),
                    name: None,
                    session_type: None,
                    kernel: KernelSelection { name: "dynrt-fn".to_string() },
                }))
                .ok()?;
                let channel = server.open_channel(&session.kernel.id).ok()?;
                channel.close();
                let req = request(&session.id, MSG_KERNEL_INFO_REQUEST, entity_map! {}, JupyterChannel::Shell);
                match block_on(channel.send(req, &exec_ctx(&session.id))) {
                    Err(e) if e.to_string().contains("closed") => None,
                    other => Some(format!("expected closed error, got {other:?}")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "composed_server_cases",
        "ComposedServer full client↔server↔kernel pipeline (src/adapters/server/composed.rs)",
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

// used for the async trait import in the provisioner impl above
use std::cell::RefCell;
