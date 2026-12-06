//! Shared helpers for the super-kernel test suites (ADR 0009): test directive
//! handlers and message-content readers.

use dyn_rt_jupyter_protocol::application::new_header;
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, msg};
use dyn_rt_jupyter_server::domain::server::ExecutionContext;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_super_kernel::domain::kernel::{
    DirectiveHandler, HandlerError, HandlerOutcome, StreamOutput,
};
use dyn_rt_super_kernel::error::SuperKernelError;

/// Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2).
#[allow(dead_code)]
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nbformat/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// A handler named `echo`: streams the `dynrt:echo` directive value (or the
/// raw code) on stdout and returns an `execute_result` map.
pub struct EchoHandler;

impl DirectiveHandler for EchoHandler {
    fn name(&self) -> &str {
        "echo"
    }

    fn handle(
        &mut self,
        directives: &EntityMap,
        request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, SuperKernelError> {
        let text = directives
            .get_str("echo")
            .map(str::to_string)
            .unwrap_or_else(|| request.code.clone());
        Ok(HandlerOutcome::result(
            vec![StreamOutput {
                name: "stdout".to_string(),
                text: format!("{text}\n"),
            }],
            entity_map! {
                "echoed" => text,
            },
        ))
    }
}

/// A handler named `fail` that always errors.
#[allow(dead_code)]
pub struct FailHandler;

impl DirectiveHandler for FailHandler {
    fn name(&self) -> &str {
        "fail"
    }

    fn handle(
        &mut self,
        _directives: &EntityMap,
        _request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, SuperKernelError> {
        Ok(HandlerOutcome::error(HandlerError {
            ename: "Boom".to_string(),
            evalue: "fail handler exploded".to_string(),
            traceback: vec!["line 1".to_string(), "line 2".to_string()],
        }))
    }
}

/// A handler named `plain` for cells without a `dynrt:kernel` directive.
pub struct PlainHandler;

impl DirectiveHandler for PlainHandler {
    fn name(&self) -> &str {
        "plain"
    }

    fn handle(
        &mut self,
        _directives: &EntityMap,
        request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, SuperKernelError> {
        Ok(HandlerOutcome::streams(vec![StreamOutput {
            name: "stdout".to_string(),
            text: format!("plain: {}", request.cell_id.as_deref().unwrap_or_default()),
        }]))
    }
}

/// Builds a shell request message of `msg_type` with an EntityMap content.
#[allow(dead_code)]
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

/// Builds a shell `execute_request` with explicit flags (the protocol builder
/// hardcodes `silent=false`).
#[allow(dead_code)]
pub fn execute_request_flags(code: &str, cell_id: &str, silent: bool) -> Message {
    use dyn_rt_jupyter_protocol::domain::exec;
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

/// Reads a message content map field as a string, for assertions.
#[allow(dead_code)]
pub fn content_str(message: &Message, key: &str) -> String {
    message
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|content| content.get_str(key))
        .unwrap_or("<missing>")
        .to_string()
}

/// Reads a message content map i64 field as a string, for assertions.
#[allow(dead_code)]
pub fn content_i64(message: &Message, key: &str) -> String {
    message
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|content| content.get(key))
        .and_then(|value| value.reflect_scalar_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "<missing>".to_string())
}

/// Reads a message content map bool field as a string, for assertions.
#[allow(dead_code)]
pub fn content_bool(message: &Message, key: &str) -> String {
    message
        .envelope
        .content
        .reflect_as_any()
        .downcast_ref::<EntityMap>()
        .and_then(|content| content.get(key))
        .and_then(|value| value.reflect_scalar_bool())
        .map(|b| b.to_string())
        .unwrap_or_else(|| "<missing>".to_string())
}

/// Renders a message as `channel:msg_type` for assertions.
#[allow(dead_code)]
pub fn kind_of(message: &Message) -> String {
    format!(
        "{}:{}",
        message.channel.as_str(),
        message.envelope.header.msg_type
    )
}
