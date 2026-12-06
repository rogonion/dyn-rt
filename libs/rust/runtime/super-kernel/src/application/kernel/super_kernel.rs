//! The super-kernel itself (ADR 0018): a [`KernelBackend`] whose language is
//! markdown. For each `execute_request` it parses the code string with
//! comrak-markdown, extracts the dyn-rt directives, and dispatches on the
//! `dynrt:kernel` directive to a registered [`DirectiveHandler`] (falling back
//! to the default handler). Handler outcomes become the protocol broadcasts
//! (`stream` / `execute_result` / `error` on iopub) plus the `execute_reply`.

use std::collections::HashMap;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};

use crate::domain::kernel::{DirectiveHandler, HandlerError, HandlerOutcome, KERNEL_DIRECTIVE};
use crate::error::SuperKernelError;

use super::directives::{directives_map, extract_directives};

/// The kernel-spec name the super-kernel provisioner answers to.
pub const SUPER_KERNEL_NAME: &str = "dynrt";

/// The dyn-rt super-kernel: markdown in, protocol messages out. Holds the
/// markdown parser and the handler registry (keyed by `dynrt:kernel` value).
pub struct SuperKernel {
    parser: ComrakParser,
    handlers: HashMap<String, Box<dyn DirectiveHandler>>,
    default_handler: Option<Box<dyn DirectiveHandler>>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl Default for SuperKernel {
    fn default() -> Self {
        SuperKernel::new()
    }
}

impl SuperKernel {
    /// A super-kernel with no handlers registered (the default handler is
    /// used for every cell).
    pub fn new() -> Self {
        SuperKernel {
            parser: ComrakParser::new(),
            handlers: HashMap::new(),
            default_handler: None,
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// Registers a handler under its own [`DirectiveHandler::name`].
    pub fn register_handler(&mut self, handler: Box<dyn DirectiveHandler>) {
        self.handlers.insert(handler.name().to_string(), handler);
    }

    /// Sets the handler for cells without a `dynrt:kernel` directive.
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

    /// Handles one `execute_request`: parse markdown → extract directives →
    /// dispatch to the handler → wrap the outcome into protocol messages.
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
        let directives =
            extract_directives(&self.parser, &exec.code).map_err(|err| ServerError::Kernel {
                message: err.to_string(),
            })?;
        let map = directives_map(&directives);
        let kernel_key = map.get_str(KERNEL_DIRECTIVE).map(str::to_string);

        let outcome = match kernel_key {
            Some(key) => match self.handlers.get_mut(&key) {
                Some(handler) => handler.handle(&map, &exec, ctx),
                None => match &mut self.default_handler {
                    Some(handler) => handler.handle(&map, &exec, ctx),
                    None => Err(SuperKernelError::NoHandler { kernel: key }),
                },
            },
            None => match &mut self.default_handler {
                Some(handler) => handler.handle(&map, &exec, ctx),
                None => Err(SuperKernelError::NoHandler {
                    kernel: "<default>".to_string(),
                }),
            },
        }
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

impl KernelBackend for SuperKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "dyn-rt-super-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: "dyn-rt super-kernel: code cells are markdown carrying dyn-rt directives"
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
                message: format!("super-kernel does not handle msg_type: {other}"),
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
