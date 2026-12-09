#![allow(dead_code)] // shared helpers: not every suite uses every helper
//! Shared helpers for the jsonpath-router-kernel test suites (ADR 0009): cell
//! builders, a stub [`KernelRouter`], message-content readers, and a lookup
//! registry pre-registered with `$.refs.add` -> the rust-fn `add` invoke.

use std::sync::Mutex;

use dyn_rt_jsonpath_router_kernel::application::kernel::LookupRegistry;
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_jupyter_protocol::application::{new_header, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{ExecutionContext, KernelReply};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_uri_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, as_map, box_reflect, entity_map};

/// Builds a code cell with one fenced directive tagged `uri` and `body`
/// (format `toml`).
pub fn cell(uri: &str, body: &str) -> String {
    format!("```toml {uri}\n{body}\n```\n")
}

/// A lookup cell: `dynrt://jsonpath-router-kernel/lookup` with the given key.
pub fn lookup_cell(key: &str) -> String {
    cell(
        "dynrt://jsonpath-router-kernel/lookup",
        &format!("key = \"{key}\"\n"),
    )
}

/// An FnRegistry with `add` (a+b) and `double` (2*x) — for the e2e tests the
/// resolved directive invokes.
pub fn registry_with_basics_fns() -> dyn_rt_rust_fn_kernel::application::kernel::FnRegistry {
    use dyn_rt_rust_fn_kernel::application::kernel::{FnContext, FnRegistry};

    let registry = FnRegistry::new();
    registry.register("add", |args: &EntityMap, _ctx: &FnContext| {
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
    registry.register("double", |args: &EntityMap, _ctx: &FnContext| {
        let x = args
            .get("x")
            .and_then(|v| v.reflect_scalar_i64())
            .unwrap_or(0);
        Ok(box_reflect(x * 2))
    });
    registry
}

/// A lookup registry with `$.refs.add` registered to the rust-fn `add`
/// invoke directive (20 + 22).
pub fn registry_with_ref() -> LookupRegistry {
    let registry = LookupRegistry::new();
    registry
        .register(
            "add-ref",
            "$.refs.add",
            ResolvedDirective::new(
                "toml",
                "dynrt://rust-fn-kernel/invoke",
                "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 20\n\n[arguments.b]\ntype = \"value\"\nvalue = 22\n",
            ),
        )
        .expect("register add-ref");
    registry
}

/// Builds a shell message of `msg_type` with `content` (the protocol builders
/// hardcode some flags, so tests build envelopes directly).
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

impl KernelRouter for StubRouter {
    fn route(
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
