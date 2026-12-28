#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the key-router-kernel test suites (ADR 0009): cell
//! builders, a stub [`KernelRouter`], message-content readers, and lookup
//! registries pre-registered for the jsonpath and hashmap processors.

use async_trait::async_trait;
use std::sync::Mutex;

use dyn_rt_jupyter_protocol::application::{new_header, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use std::sync::Arc;

use dyn_rt_key_router_kernel::adapters::registry::DefaultLookupRegistry;
use dyn_rt_key_router_kernel::domain::kernel::{JSONPATH_PROCESSOR, LookupKey, ResolvedDirective};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect, entity_map};

/// Builds a code cell with one fenced directive tagged `uri` and `body`
/// (format `toml`).
pub fn cell(uri: &str, body: &str) -> String {
    format!("```toml {uri}\n{body}\n```\n")
}

/// A lookup cell with only a `key` (default hashmap processor).
pub fn lookup_cell(key_toml: &str) -> String {
    cell(
        "dynrt://key-router-kernel/lookup",
        &format!("key = {key_toml}\n"),
    )
}

/// A lookup cell with an explicit processor `type` and a `key`.
pub fn lookup_cell_typed(processor_type: &str, key_toml: &str) -> String {
    cell(
        "dynrt://key-router-kernel/lookup",
        &format!("type = \"{processor_type}\"\nkey = {key_toml}\n"),
    )
}

/// Reads a shared key-router-kernel fixture from `libs/testdata/key-router-kernel/`
/// (ADR 0004 tier 2).
#[allow(dead_code)]
pub fn key_router_kernel_fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/key-router-kernel/"
    );
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
#[allow(dead_code)]
pub fn code_cell_of(fixture: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&key_router_kernel_fixture(fixture))
        .expect("valid ipynb");
    for cell in notebook.cells().expect("cells") {
        if cell.get_str(nb::CELL_TYPE) != Some(nb::CODE) {
            continue;
        }
        let id = cell.get_str(nb::CELL_ID).unwrap_or_default().to_string();
        let source_value = cell.get(nb::SOURCE).expect("source");
        let source = match source_value.reflect_scalar_string() {
            Some(text) => text,
            None => as_sequence(source_value)
                .expect("source sequence")
                .reflect_iter()
                .filter_map(|line| line.reflect_scalar_string())
                .collect(),
        };
        return (id, source);
    }
    panic!("no code cell in fixture {fixture}")
}

/// The fn `add` invoke directive body (20 + 22).
pub const ADD_INVOKE_BODY: &str = "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n";

/// A lookup registry with `$.refs.add` registered under the jsonpath
/// processor, pointing at the fn `add` invoke directive.
pub fn registry_with_jsonpath_ref() -> Arc<dyn LookupRegistry> {
    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
    registry
        .register_new(
            JSONPATH_PROCESSOR,
            "add-ref",
            LookupKey::new("$.refs.add".to_string()),
            ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY),
        )
        .expect("register add-ref");
    registry
}

/// A lookup registry with a NUMBER key (42) under the default hashmap
/// processor, pointing at the fn `add` invoke directive.
pub fn registry_with_hashmap_key() -> Arc<dyn LookupRegistry> {
    let registry: Arc<dyn LookupRegistry> = Arc::new(DefaultLookupRegistry::new());
    registry
        .register_new(
            dyn_rt_key_router_kernel::domain::kernel::HASHMAP_PROCESSOR,
            "answer-ref",
            LookupKey::new(42i64),
            ResolvedDirective::new("toml", "dynrt://fn-kernel/invoke", ADD_INVOKE_BODY),
        )
        .expect("register answer-ref");
    registry
}

/// An FnRegistry with `add` (a+b) and `double` (2*x) — for the e2e tests the
/// resolved directive invokes.
pub fn registry_with_basics_fns() -> dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry {
    use dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry;
    use dyn_rt_fn_kernel::domain::ctx::FnContext;
    use dyn_rt_fn_kernel::domain::kernel::register_fn;

    let registry = DefaultFnRegistry::new();
    register_fn(&registry, "add", |args: &EntityMap, _ctx: &FnContext| {
        let a = args
            .get("a")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        let b = args
            .get("b")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(a + b))
    });
    register_fn(&registry, "double", |args: &EntityMap, _ctx: &FnContext| {
        let x = args
            .get("x")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(x * 2))
    });
    registry
}

/// Builds a shell message of `msg_type` with `content`.
pub fn request_of(msg_type: &str, content: EntityMap) -> Message {
    Message {
        envelope: Envelope {
            header: new_header(msg_type, "test-session", "tester"),
            parent_header: None,
            metadata: EntityMap::new(),
            content: box_reflect(content),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// Builds a shell `execute_request` with explicit flags.
pub fn execute_request_flags(code: &str, cell_id: &str, silent: bool) -> Message {
    request_of(
        msg::EXECUTE_REQUEST,
        entity_map! {
            exec::CODE => code.to_string(),
            exec::CELL_ID => cell_id.to_string(),
            exec::SILENT => silent,
            exec::STORE_HISTORY => true,
            exec::USER_EXPRESSIONS => EntityMap::new(),
            exec::ALLOW_STDIN => true,
            exec::STOP_ON_ERROR => true,
        },
    )
}

/// A stub [`KernelRouter`]: records every routed `(kernel_name, code)` pair and
/// answers with a canned execute_reply. Fails for the spec name `fail`.
pub struct StubRouter {
    /// Every routed call: `(kernel_name, code)`.
    pub routed: Mutex<Vec<(String, String)>>,
}

impl StubRouter {
    pub fn new() -> Self {
        StubRouter {
            routed: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait(?Send)]
impl KernelRouter for StubRouter {
    async fn route(
        &self,
        kernel_name: &str,
        message: Message,
        _ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        if kernel_name == "fail" {
            return Err(ServerError::Kernel {
                message: "downstream kernel exploded".to_string(),
            });
        }
        let content = message
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .expect("execute content map");
        let exec_req = parse_execute_request(content)?;
        self.routed
            .lock()
            .expect("routed lock")
            .push((kernel_name.to_string(), exec_req.code.clone()));
        let reply = Message {
            envelope: reply_envelope(
                &message.envelope,
                msg::EXECUTE_REPLY,
                box_reflect(entity_map! {
                    "status" => "ok".to_string(),
                    "execution_count" => 1i64,
                    "user_expressions" => EntityMap::new(),
                }),
            ),
            channel: Channel::Shell,
        };
        Ok(KernelReply {
            reply: Some(reply),
            broadcasts: Vec::new(),
        })
    }
}

/// Reads the `text/plain` data of an execute_result broadcast, if present.
pub fn result_text(msg: &Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    let data = content.get("data")?;
    let data = as_map(data)?;
    let text = data.reflect_get(&box_reflect("text/plain".to_string()))?;
    text.reflect_scalar_string()
}

/// Reads the `evalue` of an error broadcast, if present.
pub fn error_text(msg: &Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    content.get_str("evalue").map(str::to_string)
}

/// Reads the `status` of an execute_reply.
pub fn reply_status(msg: &Message) -> Option<String> {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()?;
    content.get_str("status").map(str::to_string)
}

/// Reads the `code` of an execute_request envelope.
pub fn request_code(msg: &Message) -> String {
    let content = msg
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .expect("execute content map");
    parse_execute_request(content)
        .expect("execute request")
        .code
}
