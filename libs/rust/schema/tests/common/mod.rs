#![allow(clippy::duplicate_mod)]
#![allow(dead_code)]
#[allow(unused_imports)]
pub use dyn_rt_test_support::fixtures;

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt_jupyter_notebook_runtime::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnHandler, FnRegistry};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{
    KernelBackend, KernelProvisioner, ProvisionerError,
};
use dyn_rt_jupyter_notebook_runtime::domain::models::{
    CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec,
};
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_path::domain::SetMode;
use dyn_rt_path_notebook::adapters::{ChannelReferenceExecutor, ComposedPathNotebookRuntime};
use dyn_rt_path_notebook::domain::{REF_FN, REFERENCE_SCHEME, ReferenceExecutor, SCHEME_FN};
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

/// A wire-safe fn reference: `{scheme: "fn", fn: slug}`.
pub fn fn_ref(slug: &str) -> EntityMap {
    entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => slug.to_string() }
}

struct FnProvisioner {
    handlers: Vec<(&'static str, Vec<String>, FnHandler)>,
}

#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        Ok(vec![KernelSpec {
            name: "dynrt-fn".to_string(),
            display_name: "dyn-rt fn".to_string(),
            language: "rust".to_string(),
            metadata: EntityMap::new(),
        }])
    }

    async fn launch(
        &self,
        name: &str,
        _metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        let backend = FnKernelBackend::new();
        for (slug, required, handler) in &self.handlers {
            backend
                .register_fn(slug, required.clone(), handler.clone())
                .map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        }
        Ok(Box::new(backend))
    }
}

/// Build ONE shared reference executor over a composed server running the fn
/// kernel with the given handlers: `(slug, required_args, handler)`.
pub fn fn_executor(
    handlers: Vec<(&'static str, Vec<&'static str>, FnHandler)>,
) -> Rc<dyn ReferenceExecutor> {
    let contents = Rc::new(InMemoryContents::new());
    contents.put(
        "test.ipynb",
        box_reflect(entity_map! { "nbformat" => 4i64, NB_CELLS => Vec::<EntityMap>::new() }),
    );
    let provisioner = FnProvisioner {
        handlers: handlers
            .into_iter()
            .map(|(slug, args, h)| (slug, args.iter().map(|a| a.to_string()).collect(), h))
            .collect(),
    };
    let server = Rc::new(ComposedServer::new(Rc::new(provisioner), contents));
    let client = InProgramClient::over_server(server);
    let session = block_on(client.create_or_get_session(CreateSessionRequest {
        path: "test.ipynb".to_string(),
        name: None,
        session_type: None,
        kernel: KernelSelection {
            name: "dynrt-fn".to_string(),
        },
    }))
    .expect("session");
    let channel = block_on(client.connect_channels(&session.kernel.id)).expect("channel");
    let ctx = ExecutionContext {
        session_id: session.id,
        notebook_metadata: EntityMap::new(),
        cell_metadata: None,
    };
    Rc::new(ChannelReferenceExecutor::new(channel, ctx))
}

/// Build a registry backed by the shared executor that runs the given slug
/// for each (name, path) ref.
#[allow(dead_code)]
pub fn fn_registry_with(
    executor: &Rc<dyn ReferenceExecutor>,
    refs: &[(&str, &str, &str)],
    default: Option<&str>,
) -> ComposedPathNotebookRuntime {
    let mut runtime = ComposedPathNotebookRuntime::new(executor.clone());
    for (name, path, slug) in refs {
        runtime
            .register_ref(name, path, fn_ref(slug), SetMode::FailIfExists)
            .expect("register_ref failed in test setup");
    }
    if let Some(slug) = default {
        runtime.set_default(fn_ref(slug));
    }
    runtime
}

// -- mock reference executor (for port-level domain tests, no server) ----------

use std::cell::RefCell;

use dyn_rt_path_notebook::domain::PathNotebookError;

pub type CallLog = Rc<RefCell<Vec<(EntityMap, Option<EntityMap>)>>>;

/// A mock executor: records each (reference, args), returns a fixed result or
/// a fixed error.
pub struct MockExecutor {
    pub calls: CallLog,
    pub result: EntityMap,
    pub error: Option<String>,
}

impl MockExecutor {
    pub fn new(result: EntityMap) -> Self {
        MockExecutor {
            calls: Rc::new(RefCell::new(Vec::new())),
            result,
            error: None,
        }
    }

    pub fn failing(msg: &str) -> Self {
        MockExecutor {
            calls: Rc::new(RefCell::new(Vec::new())),
            result: EntityMap::new(),
            error: Some(msg.to_string()),
        }
    }
}

#[async_trait(?Send)]
impl ReferenceExecutor for MockExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError> {
        self.calls
            .borrow_mut()
            .push((reference.clone(), args.cloned()));
        match &self.error {
            Some(msg) => Err(PathNotebookError::ExecutionFailed(msg.clone())),
            None => Ok(self.result.clone()),
        }
    }
}
