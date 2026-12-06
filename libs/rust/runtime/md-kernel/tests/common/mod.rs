//! Shared helpers for the md-kernel test suites (ADR 0009): test directive
//! handlers and message-content readers.

use dyn_rt_comrak_markdown::domain::{AstNode, NodeValue};
use dyn_rt_jupyter_protocol::application::new_header;
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, msg};
use dyn_rt_jupyter_server::domain::server::ExecutionContext;
use dyn_rt_md_kernel::domain::kernel::{
    DirectiveHandler, HandlerError, HandlerOutcome, StreamOutput,
};
use dyn_rt_md_kernel::error::MdKernelError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

/// Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2).
#[allow(dead_code)]
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nbformat/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Reads a shared md-kernel fixture from `libs/testdata/md-kernel/`
/// (ADR 0004 tier 2).
pub fn md_kernel_fixture(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/md-kernel/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Loads an `.ipynb` fixture and returns its first code cell as
/// `(cell_id, source)` — `source` joins the nbformat line-array form.
pub fn code_cell_of(fixture: &str) -> (String, String) {
    use dyn_rt_jupyter_protocol::adapters::nbformat::serde_json::SerdeJsonNotebookCodec;
    use dyn_rt_jupyter_protocol::domain::NotebookCodec;
    use dyn_rt_jupyter_protocol::domain::nb;
    use dyn_rt_reflect::as_sequence;

    let codec = SerdeJsonNotebookCodec;
    let notebook = codec
        .from_json(&md_kernel_fixture(fixture))
        .expect("valid ipynb");
    for cell in notebook.cells().expect("cells") {
        if cell.get_str(nb::CELL_TYPE) != Some(nb::CODE) {
            continue;
        }
        let id = cell.get_str(nb::CELL_ID).unwrap_or_default().to_string();
        let source_value = cell.get(nb::SOURCE).expect("source");
        // nbformat source is either one string or an array of line strings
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
    panic!("fixture {fixture} has no code cell");
}

/// A handler named `echo` (tags `demo`, capabilities `stream`): streams the
/// `echo` instruction directive's payload (or the raw code) and returns an
/// `execute_result` map.
pub struct EchoHandler;

impl DirectiveHandler for EchoHandler {
    fn name(&self) -> &str {
        "echo"
    }

    fn tags(&self) -> Vec<String> {
        vec!["demo".to_string()]
    }

    fn capabilities(&self) -> Vec<String> {
        vec!["stream".to_string()]
    }

    fn handle<'a>(
        &mut self,
        _ast: &'a AstNode<'a>,
        directives: &EntityMap,
        request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError> {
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

/// A handler named `ast` (tags `inspect`): counts code blocks in the AST it
/// is forwarded — proving the md kernel passes the parsed AST, not just the
/// directive map.
#[allow(dead_code)]
pub struct AstHandler;

impl DirectiveHandler for AstHandler {
    fn name(&self) -> &str {
        "ast"
    }

    fn tags(&self) -> Vec<String> {
        vec!["inspect".to_string()]
    }

    fn handle<'a>(
        &mut self,
        ast: &'a AstNode<'a>,
        _directives: &EntityMap,
        _request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError> {
        let mut code_blocks = 0usize;
        let mut dynrt_blocks = 0usize;
        let mut stack: Vec<&AstNode> = vec![ast];
        while let Some(node) = stack.pop() {
            if let NodeValue::CodeBlock(block) = &node.data.borrow().value {
                code_blocks += 1;
                if block.info.contains("dynrt.") || block.info.contains("dynrt=") {
                    dynrt_blocks += 1;
                }
            }
            stack.extend(node.children());
        }
        Ok(HandlerOutcome::streams(vec![StreamOutput {
            name: "stdout".to_string(),
            text: format!("code_blocks={code_blocks} dynrt_blocks={dynrt_blocks}\n"),
        }]))
    }
}

/// A handler named `fail` that always errors.
#[allow(dead_code)]
pub struct FailHandler;

impl DirectiveHandler for FailHandler {
    fn name(&self) -> &str {
        "fail"
    }

    fn handle<'a>(
        &mut self,
        _ast: &'a AstNode<'a>,
        _directives: &EntityMap,
        _request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError> {
        Ok(HandlerOutcome::error(HandlerError {
            ename: "Boom".to_string(),
            evalue: "fail handler exploded".to_string(),
            traceback: vec!["line 1".to_string(), "line 2".to_string()],
        }))
    }
}

/// A handler named `code-echo` that streams the ENTIRE code string it was
/// forwarded, verbatim (newlines escaped) — proving the md kernel passes the
/// whole markdown through untouched.
#[allow(dead_code)]
pub struct CodeEchoHandler;

impl DirectiveHandler for CodeEchoHandler {
    fn name(&self) -> &str {
        "code-echo"
    }

    fn handle<'a>(
        &mut self,
        _ast: &'a AstNode<'a>,
        _directives: &EntityMap,
        request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError> {
        Ok(HandlerOutcome::streams(vec![StreamOutput {
            name: "stdout".to_string(),
            text: format!("code={}\n", request.code.replace('\n', "\\n")),
        }]))
    }
}

/// A handler named `plain` for cells without a kernel request.
pub struct PlainHandler;

impl DirectiveHandler for PlainHandler {
    fn name(&self) -> &str {
        "plain"
    }

    fn handle<'a>(
        &mut self,
        _ast: &'a AstNode<'a>,
        _directives: &EntityMap,
        request: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        _ctx: &ExecutionContext,
    ) -> Result<HandlerOutcome, MdKernelError> {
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
