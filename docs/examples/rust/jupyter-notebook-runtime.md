# Examples — `jupyter-notebook-runtime` (Rust): the composed server pipeline and the absorbed execution core

Module crate: `dyn-rt-jupyter-notebook-runtime` (`libs/rust/jupyter-notebook-runtime`, ADR 0017/0018), also in the `dyn-rt` facade as feature `jupyter-notebook-runtime` (`dyn_rt::jupyter_notebook_runtime`; `jupyter-notebook-runtime-fn` adds the fn kernel backend, `jupyter-notebook-runtime-file-store` the `.ipynb` locator + schema validation). The former `notebook-runtime` module (ADR 0011) is absorbed here (ADR 0018) and its folder deleted. Snippets import the module crate directly. Every snippet below was executed against the current code; the ports' futures are non-`Send` by design (entity values may be non-`Send`), so examples drive them with the std-only `adapters::block_on::block_on` — no executor needed.

## Full pipeline: composed server + fn kernel + in-program client

The fn setup with the general hub, step by step (boundaries: client↔server via client-face ports, server↔kernel via frames; the document lives in the `ContentsService`, the callables in the kernel's `FnRegistry`):

1. **Setup** — compose `ComposedServer::new(provisioner, contents)` and accept the kernel-registry extension. The provisioner launches `FnKernelBackend` by kernel name; fns are registered in-program through `FnRegistry` (a wire client can only invoke). The contents service holds the notebook document whose cell carries the invocation `metadata.dynrt {fn, args}`.
2. **Session boot** — the client asks `create_or_get_session({path, kernel})`; the server fetches the notebook (`ContentsService::get`), propagates its `metadata` into `start_kernel` → `KernelProvisioner::launch`, and returns a `SessionModel` binding path ↔ kernel.
3. **Channel** — `connect_channels(kernel_id)`; in a real server this is the `WS /api/kernels/{id}/channels` route, here the in-program client over the hub.
4. **Execute** — the client sends `execute_request {code, cell_id}`; the server locates the cell in the stored document (`cell_by_id` → `ExecutionContext.cell_metadata`), skips vendor `dynrt.*` frames to the extensions, and forwards the rest to `KernelBackend::handle_request` (busy → execute → reply → idle, parent-correlated).
5. **Observe + save-back** — the client subscribed to the channel sees the iopub stream, awaits the correlated `execute_reply` (`ReplyWaiter`), and saves outputs back through `ContentsClient::save` (the server never writes outputs into the `.ipynb` itself).

```rust
use std::rc::Rc;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::client::InProgramClient;
use dyn_rt_jupyter_notebook_runtime::adapters::extensions::{InMemoryKernelRegistry, KernelRegistryExtension};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_backend::FnKernelBackend;
use dyn_rt_jupyter_notebook_runtime::adapters::server::{ComposedServer, InMemoryContents};
use dyn_rt_jupyter_notebook_runtime::application::message::request;
use dyn_rt_jupyter_notebook_runtime::async_trait;
use dyn_rt_jupyter_notebook_runtime::domain::client::ports::{KernelClient, SessionClient};
use dyn_rt_jupyter_notebook_runtime::domain::extensions::{FnRegistry, KernelRegistryProvider};
use dyn_rt_jupyter_notebook_runtime::domain::kernel::{KernelBackend, KernelProvisioner, ProvisionerError};
use dyn_rt_jupyter_notebook_runtime::domain::models::{CreateSessionRequest, ExecutionContext, KernelSelection, KernelSpec};
use dyn_rt_jupyter_notebook_runtime::domain::wire::*;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

// a provisioner that launches the fn backend by name, listing specs from the kernel registry
struct FnProvisioner { registry: Rc<InMemoryKernelRegistry> }
#[async_trait(?Send)]
impl KernelProvisioner for FnProvisioner {
    async fn list_specs(&self) -> Result<Vec<KernelSpec>, ProvisionerError> {
        self.registry.list().await.map_err(|e| ProvisionerError::Adapter(Box::new(e)))
    }
    async fn launch(&self, name: &str, _md: Option<EntityMap>) -> Result<Box<dyn KernelBackend>, ProvisionerError> {
        assert_eq!(name, "dynrt-fn");
        let backend = FnKernelBackend::new();
        backend.register_fn("add", vec!["a".into(), "b".into()], Rc::new(|args| {
            Ok(entity_map! { "value" => args.get_i64("a").unwrap_or(0) + args.get_i64("b").unwrap_or(0) })
        })).map_err(|e| ProvisionerError::Adapter(Box::new(e)))?;
        Ok(Box::new(backend))
    }
}

let registry = Rc::new(InMemoryKernelRegistry::new().with_spec(KernelSpec {
    name: "dynrt-fn".into(), display_name: "dyn-rt fn".into(), language: "rust".into(), metadata: EntityMap::new(),
}));
let contents = Rc::new(InMemoryContents::new());
contents.put("report.ipynb", box_reflect(entity_map! {
    NB_CELLS => vec![entity_map! {
        CELL_TYPE => "code".to_string(), CELL_ID => "cell-1".to_string(), CELL_SOURCE => "add".to_string(),
        CELL_METADATA => entity_map! { DYNRT_METADATA => entity_map! {
            DYNRT_FN => "add".to_string(), DYNRT_ARGS => entity_map! { "a" => 10i64, "b" => 32i64 } } },
    }],
}));
let server = Rc::new(ComposedServer::new(Rc::new(FnProvisioner { registry: registry.clone() }), contents)
    .with_extension(Rc::new(KernelRegistryExtension::new(registry))));

// client over the server hub — never touches the kernel directly
let client = InProgramClient::over_server(server);
let session = block_on(client.create_or_get_session(CreateSessionRequest {
    path: "report.ipynb".into(), name: None, session_type: None,
    kernel: KernelSelection { name: "dynrt-fn".into() },
})).unwrap();
let channel = block_on(client.connect_channels(&session.kernel.id)).unwrap();
let req = request(&session.id, MSG_EXECUTE_REQUEST,
    entity_map! { CONTENT_CODE => "add".to_string(), CONTENT_CELL_ID => "cell-1".to_string() },
    JupyterChannel::Shell);
let ctx = ExecutionContext { session_id: session.id.clone(), notebook_metadata: EntityMap::new(), cell_metadata: None };
block_on(channel.send(req, &ctx)).unwrap();
// frames emitted on the channel: busy, execute_input, execute_result ({value:42} from the cell's args), execute_reply ok, idle
```

The sections below cover the absorbed in-process execution core (`Locator`/`KernelDispatcher`/`NotebookRuntime`), which remains for path-notebook/schema; the fn backend above no longer uses it.

## Hook references from other modules

path-notebook turns registry entries into these frames — see
[path-notebook.md](path-notebook.md): `{scheme: "fn", fn, args}` references run
an fn slug in the kernel's `FnRegistry`; `{scheme: "cell", notebook, cell}`
references are located by the server in the stored notebook and executed via
`content.cell_id`. Schema's converter/validator registries use the same
mechanism — see [schema.md](schema.md).

(The former notebook-runtime module's in-process execution core —
`Locator`/`KernelDispatcher`/`NotebookRuntime` and their adapters — is deleted
per ADR 0018 amendment 3; nothing here depends on it.)
