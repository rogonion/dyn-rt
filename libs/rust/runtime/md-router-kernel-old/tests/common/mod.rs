//! Shared helpers for the md-router-kernel test suites (ADR 0009): a stub
//! [`KernelRouter`], a real downstream `KernelBackend` (echo), fixture
//! loaders, and message-content readers.

use std::sync::Mutex;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{new_header, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, KernelSpec, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_router_kernel_old::application::kernel::extract_cell;
use dyn_rt_md_router_kernel_old::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

/// Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2).
#[allow(dead_code)]
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nbformat/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// Reads a shared md-router-kernel fixture from `libs/testdata/md-router-kernel-old/`
/// (ADR 0004 tier 2).
pub fn md_router_kernel_fixture(name: &str) -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../testdata/md-router-kernel-old/"
    );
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
        .from_json(&md_router_kernel_fixture(fixture))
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

/// A stub [`KernelRouter`]: records every routed `(kernel_name, code)` pair
/// and answers with a canned stream + execute_reply. Fails for the spec name
/// `fail`.
#[allow(dead_code)]
pub struct StubRouter {
    pub specs: Vec<KernelSpec>,
    /// Every routed call: `(kernel_name, code, proxy_stamp)`.
    pub routed: Mutex<Vec<(String, String, Option<String>)>>,
}

impl StubRouter {
    /// Specs: `echo` (metadata tags `demo`, capabilities `stream`), `ast`
    /// (metadata tags `inspect`), and `fail`.
    #[allow(dead_code)]
    pub fn new() -> Self {
        StubRouter {
            specs: vec![
                KernelSpec {
                    name: "echo".to_string(),
                    display_name: "Echo".to_string(),
                    language: "echo".to_string(),
                    metadata: entity_map! {
                        "tags" => vec!["demo".to_string()],
                        "capabilities" => vec!["stream".to_string()],
                    },
                },
                KernelSpec {
                    name: "ast".to_string(),
                    display_name: "Ast".to_string(),
                    language: "ast".to_string(),
                    metadata: entity_map! {
                        "tags" => vec!["inspect".to_string()],
                    },
                },
                KernelSpec {
                    name: "fail".to_string(),
                    display_name: "Fail".to_string(),
                    language: "fail".to_string(),
                    metadata: EntityMap::new(),
                },
            ],
            routed: Mutex::new(Vec::new()),
        }
    }
}

impl KernelRouter for StubRouter {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(self.specs.clone())
    }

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
        let exec = parse_execute_request(content)?;
        let stamp = message
            .envelope
            .metadata
            .get_str("dynrt.proxied_by")
            .map(str::to_string);
        self.routed
            .lock()
            .expect("routed lock")
            .push((kernel_name.to_string(), exec.code, stamp));
        let stream = Message {
            envelope: reply_envelope(
                &message.envelope,
                msg::STREAM,
                box_reflect(entity_map! {
                    "name" => "stdout".to_string(),
                    "text" => format!("proxied to {kernel_name}\n"),
                }),
            ),
            channel: Channel::Iopub,
        };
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
            broadcasts: vec![stream],
        })
    }
}

/// A real downstream [`KernelBackend`] (kernelspec `echo`): parses the cell
/// markdown itself and streams the `dynrt.echo` instruction payload — proving
/// proxied kernels receive the full code and speak the normal port.
#[allow(dead_code)]
pub struct EchoKernel;

impl KernelBackend for EchoKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "echo-kernel".to_string(),
            language_info: LanguageInfo {
                name: "echo".to_string(),
                version: "0.1".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".echo".to_string(),
            },
            banner: "echo kernel".to_string(),
        }
    }

    fn handle(
        &mut self,
        request: &Message,
        _ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let content = request
            .envelope
            .content
            .reflect_as_any()
            .downcast_ref::<EntityMap>()
            .ok_or_else(|| ServerError::InvalidRequest {
                message: "execute_request content is not a map".to_string(),
            })?;
        let exec = parse_execute_request(content)?;
        let parser = ComrakParser::new();
        let cell = extract_cell(&parser, &exec.code).map_err(|err| ServerError::Kernel {
            message: err.to_string(),
        })?;
        let text = cell
            .instructions
            .iter()
            .find(|d| d.key.domain == "echo")
            .map(|d| d.value.clone())
            .unwrap_or_else(|| exec.code.clone());
        let stream = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::STREAM,
                box_reflect(entity_map! {
                    "name" => "stdout".to_string(),
                    "text" => format!("echo says: {text}\n"),
                }),
            ),
            channel: Channel::Iopub,
        };
        let reply = Message {
            envelope: reply_envelope(
                &request.envelope,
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
            broadcasts: vec![stream],
        })
    }

    fn interrupt(&mut self) -> Result<(), ServerError> {
        Ok(())
    }

    fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> {
        Ok(())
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
