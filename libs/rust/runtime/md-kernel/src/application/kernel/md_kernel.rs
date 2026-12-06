//! The md kernel itself (ADR 0018): a [`KernelBackend`] whose language is
//! markdown, acting as an internal kernel registry + router. For each
//! `execute_request` it parses the code string with comrak-markdown,
//! extracts the cell's directives, parses ONLY the kernel-request
//! configuration (`dynrt.md-kernel.config`), routes to the matching
//! registered [`DirectiveHandler`] (exact name, else tags/capabilities in
//! declared order, else the default handler), and forwards the parsed AST
//! root + directive map + request to it. Handler outcomes become the
//! protocol broadcasts (`stream` / `execute_result` / `error` on iopub) plus
//! the `execute_reply`.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::kernel::{DirectiveHandler, HandlerError, HandlerOutcome, KernelRequest};
use crate::error::MdKernelError;

use super::directives::{directives_map, kernel_request_of, parse_kernel_config, with_parsed_cell};

/// The kernel-spec name the md kernel provisioner answers to.
pub const KERNEL_SPEC_NAME: &str = "dynrt";

/// One registered handler in the md kernel's registry, with the routing
/// metadata the handler declares about itself.
pub struct HandlerEntry {
    /// The handler's name (exact-match routing key).
    pub name: String,
    /// Tags the handler answers to.
    pub tags: Vec<String>,
    /// Capabilities the handler offers.
    pub capabilities: Vec<String>,
    /// The handler itself.
    pub handler: Box<dyn DirectiveHandler>,
}

/// The dyn-rt md kernel: markdown in, protocol messages out. Holds the
/// markdown parser and the handler registry.
pub struct MdKernel {
    parser: ComrakParser,
    entries: Vec<HandlerEntry>,
    default_handler: Option<Box<dyn DirectiveHandler>>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl Default for MdKernel {
    fn default() -> Self {
        MdKernel::new()
    }
}

impl MdKernel {
    /// An md kernel with no handlers registered (the default handler is used
    /// for every cell).
    pub fn new() -> Self {
        MdKernel {
            parser: ComrakParser::new(),
            entries: Vec::new(),
            default_handler: None,
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// Registers a handler; the routing metadata comes from the handler's own
    /// `name()` / `tags()` / `capabilities()`.
    pub fn register_handler(&mut self, handler: Box<dyn DirectiveHandler>) {
        self.entries.push(HandlerEntry {
            name: handler.name().to_string(),
            tags: handler.tags(),
            capabilities: handler.capabilities(),
            handler,
        });
    }

    /// Sets the handler for cells without a kernel request.
    pub fn set_default_handler(&mut self, handler: Box<dyn DirectiveHandler>) {
        self.default_handler = Some(handler);
    }

    /// The current execution count (number of `execute_request`s handled).
    pub fn execution_count(&self) -> i64 {
        self.execution_count
    }

    /// Whether an interrupt was requested since the last execution.
    pub fn interrupted(&self) -> bool {
        self.interrupted
    }

    /// The shutdown/restart flags seen so far.
    pub fn shutdowns(&self) -> &[bool] {
        &self.shutdowns
    }

    /// Routes a kernel request to a registered handler: exact `name` match
    /// first, then the first entry (in registration order) containing the
    /// request's first tag, then its second tag, …, then likewise for
    /// capabilities. `None` when nothing matches.
    fn route<'e>(
        entries: &'e mut [HandlerEntry],
        request: &KernelRequest,
    ) -> Option<&'e mut Box<dyn DirectiveHandler>> {
        let index = Self::route_index(entries, request)?;
        Some(&mut entries[index].handler)
    }

    /// The index of the entry a kernel request routes to: exact `name` match
    /// first, then the first entry (in registration order) containing the
    /// request's first tag, then its second tag, …, then likewise for
    /// capabilities.
    fn route_index(entries: &[HandlerEntry], request: &KernelRequest) -> Option<usize> {
        if let Some(name) = &request.name {
            if let Some(pos) = entries.iter().position(|e| &e.name == name) {
                return Some(pos);
            }
        }
        for tag in &request.tags {
            if let Some(pos) = entries.iter().position(|e| e.tags.iter().any(|t| t == tag)) {
                return Some(pos);
            }
        }
        for capability in &request.capabilities {
            if let Some(pos) = entries
                .iter()
                .position(|e| e.capabilities.iter().any(|c| c == capability))
            {
                return Some(pos);
            }
        }
        None
    }

    /// Handles one `execute_request`: parse markdown → extract directives →
    /// parse kernel config → route → forward AST + directives to the
    /// handler → wrap the outcome into protocol messages.
    fn execute(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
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

        let parser = self.parser.clone();
        let mut entries = std::mem::take(&mut self.entries);
        let mut default_handler = self.default_handler.take();
        let outcome = with_parsed_cell(&parser, &exec.code, |ast, cell| {
            // parse ONLY the kernel-request configuration; instruction
            // directives are forwarded raw via the directive map
            let (kernel_request, kernel_config) = match &cell.kernel_request {
                Some(raw_request) => {
                    let config = parse_kernel_config(&raw_request.format, &raw_request.raw)?;
                    let parsed =
                        kernel_request_of(&*config, &raw_request.format, &raw_request.raw)?;
                    (Some(parsed), Some(config))
                }
                None => (None, None),
            };
            let map = directives_map(cell, kernel_config);
            let handler = match &kernel_request {
                Some(kernel_request) => Self::route(&mut entries, kernel_request),
                None => None,
            };
            let handler = match handler {
                Some(handler) => handler,
                None => match default_handler.as_mut() {
                    Some(handler) => handler,
                    None => {
                        return Err(MdKernelError::NoHandler {
                            kernel: kernel_request
                                .as_ref()
                                .and_then(|r| r.name.clone())
                                .unwrap_or_else(|| "<default>".to_string()),
                        });
                    }
                },
            };
            handler.handle(ast, &map, &exec, ctx)
        });
        self.entries = entries;
        self.default_handler = default_handler;
        let outcome = outcome
            .map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?
            .unwrap_or_else(|err| {
                HandlerOutcome::error(HandlerError {
                    ename: "HandlerError".to_string(),
                    evalue: err.to_string(),
                    traceback: Vec::new(),
                })
            });

        self.execution_count += 1;
        self.interrupted = false;
        let count = self.execution_count;

        let mut broadcasts = Vec::new();
        if !exec.silent {
            for stream in &outcome.streams {
                broadcasts.push(stream_message(request, &stream.name, &stream.text));
            }
            if let Some(result) = &outcome.result {
                broadcasts.push(execute_result_message(request, count, result));
            }
            if let Some(error) = &outcome.error {
                broadcasts.push(error_message(request, error));
            }
        }
        let status = if outcome.error.is_some() {
            "error"
        } else {
            "ok"
        };
        let reply_content = entity_map! {
            "status" => status.to_string(),
            "execution_count" => count,
            "user_expressions" => EntityMap::new(),
        };
        let reply = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::EXECUTE_REPLY,
                box_reflect(reply_content),
            ),
            channel: Channel::Shell,
        };
        Ok(KernelReply {
            reply: Some(reply),
            broadcasts,
        })
    }
}

impl KernelBackend for MdKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "dyn-rt-md-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "dyn-rt md-kernel: code cells are markdown carrying dyn-rt directives"
                .to_string(),
        }
    }

    fn handle(
        &mut self,
        request: &Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        match request.envelope.header.msg_type.as_str() {
            msg::EXECUTE_REQUEST => self.execute(request, ctx),
            msg::SHUTDOWN_REQUEST => {
                let restart = request
                    .envelope
                    .content
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .and_then(|content| content.get("restart"))
                    .and_then(|value| value.reflect_scalar_bool())
                    .unwrap_or(false);
                self.shutdowns.push(restart);
                let content = entity_map! {
                    "restart" => restart,
                };
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::SHUTDOWN_REPLY,
                            box_reflect(content),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            msg::INTERRUPT_REQUEST => {
                self.interrupted = true;
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::INTERRUPT_REPLY,
                            box_reflect(EntityMap::new()),
                        ),
                        channel: Channel::Shell,
                    }),
                    broadcasts: Vec::new(),
                })
            }
            other => Err(ServerError::InvalidRequest {
                message: format!("md-kernel does not handle msg_type: {other}"),
            }),
        }
    }

    fn interrupt(&mut self) -> Result<(), ServerError> {
        self.interrupted = true;
        Ok(())
    }

    fn shutdown(&mut self, restart: bool) -> Result<(), ServerError> {
        self.shutdowns.push(restart);
        Ok(())
    }
}

/// Builds an iopub `stream` broadcast parented to `request`.
pub fn stream_message(request: &Message, name: &str, text: &str) -> Message {
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::STREAM,
            box_reflect(entity_map! {
                "name" => name.to_string(),
                "text" => text.to_string(),
            }),
        ),
        channel: Channel::Iopub,
    }
}

/// Builds an iopub `execute_result` broadcast parented to `request`.
pub fn execute_result_message(
    request: &Message,
    execution_count: i64,
    result: &EntityMap,
) -> Message {
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::EXECUTE_RESULT,
            box_reflect(entity_map! {
                "execution_count" => execution_count,
                "data" => entity_map! {
                    "text/plain" => result.reflect_stable_string(),
                },
                "metadata" => EntityMap::new(),
            }),
        ),
        channel: Channel::Iopub,
    }
}

/// Builds an iopub `error` broadcast parented to `request`.
pub fn error_message(request: &Message, error: &HandlerError) -> Message {
    Message {
        envelope: reply_envelope(
            &request.envelope,
            msg::ERROR,
            box_reflect(entity_map! {
                "ename" => error.ename.clone(),
                "evalue" => error.evalue.clone(),
                "traceback" => error.traceback.clone(),
            }),
        ),
        channel: Channel::Iopub,
    }
}
