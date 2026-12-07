//! The reference router kernel itself (ADR 0018/0019): a `KernelBackend`
//! (kernelspec `reference-router`) that resolves a lookup key through the
//! shared [`ReferenceRegistry`] to a [`Reference`], and for `op = "run"`
//! re-routes the referenced code/cell to its kernel via the server's
//! [`KernelRouter`] — passing the original execution flags through untouched.
//! Form-B references (notebook + cell_id) are read through the server's
//! contents service first.

use std::sync::Arc;

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_jupyter_protocol::application::{new_header, parse_execute_request, reply_envelope};
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, exec, msg};
use dyn_rt_jupyter_server::domain::server::{
    ContentsService, ExecutionContext, KernelBackend, KernelInfo, KernelReply, LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_md_router_kernel::domain::kernel::KernelRouter;
use dyn_rt_reflect::{EntityMap, Reflect, as_sequence, box_reflect, entity_map};

use crate::domain::kernel::{OP_RUN, Reference};
use crate::error::ReferenceRouterError;

use super::invoke::parse_lookup;
use super::registry::ReferenceRegistry;

/// The reference router kernel over a shared registry + the server's router
/// and (optionally) contents service.
pub struct ReferenceRouterKernel {
    parser: ComrakParser,
    registry: Arc<ReferenceRegistry>,
    router: Arc<dyn KernelRouter>,
    contents: Option<Arc<dyn ContentsService>>,
    default_db: Option<String>,
    execution_count: i64,
    interrupted: bool,
    shutdowns: Vec<bool>,
}

impl ReferenceRouterKernel {
    pub fn new(
        registry: Arc<ReferenceRegistry>,
        router: Arc<dyn KernelRouter>,
        contents: Option<Arc<dyn ContentsService>>,
        default_db: Option<String>,
    ) -> Self {
        ReferenceRouterKernel {
            parser: ComrakParser::new(),
            registry,
            router,
            contents,
            default_db,
            execution_count: 0,
            interrupted: false,
            shutdowns: Vec::new(),
        }
    }

    /// The shared provider registry.
    pub fn registry(&self) -> &Arc<ReferenceRegistry> {
        &self.registry
    }

    /// The current execution count.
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

    /// Resolves the cell's lookup to a reference (op-independent).
    fn resolve_reference(
        &self,
        code: &str,
    ) -> Result<(crate::application::kernel::LookupRequest, Reference), ReferenceRouterError> {
        let request = parse_lookup(&self.parser, code, self.default_db.as_deref())?;
        let reference = self
            .registry
            .resolve(
                &request.db_type,
                &request.params_format,
                &request.params_raw,
            )?
            .ok_or_else(|| ReferenceRouterError::UnknownReference {
                key: request.params_raw.clone(),
            })?;
        Ok((request, reference))
    }

    /// Reads a cell's source from a notebook via the contents service.
    fn cell_source(&self, notebook: &str, cell_id: &str) -> Result<String, ReferenceRouterError> {
        let contents =
            self.contents
                .as_ref()
                .ok_or_else(|| ReferenceRouterError::ResolveFailed {
                    message: "form-B reference (notebook+cell_id) but no contents service wired"
                        .to_string(),
                })?;
        let model =
            contents
                .get(notebook, true)
                .map_err(|err| ReferenceRouterError::ResolveFailed {
                    message: err.to_string(),
                })?;
        let nb_tree = match model.content {
            dyn_rt_jupyter_server::domain::server::Content::Notebook(nb) => nb,
            _ => {
                return Err(ReferenceRouterError::ResolveFailed {
                    message: format!("{notebook} is not a notebook"),
                });
            }
        };
        for cell in nb_tree.cells().unwrap_or_default() {
            if cell.get_str(dyn_rt_jupyter_protocol::domain::nb::CELL_ID) == Some(cell_id) {
                let source = cell
                    .get(dyn_rt_jupyter_protocol::domain::nb::SOURCE)
                    .expect("source");
                return Ok(match source.reflect_scalar_string() {
                    Some(text) => text,
                    None => as_sequence(source)
                        .expect("source sequence")
                        .reflect_iter()
                        .filter_map(|line| line.reflect_scalar_string())
                        .collect(),
                });
            }
        }
        Err(ReferenceRouterError::ResolveFailed {
            message: format!("cell '{cell_id}' not found in {notebook}"),
        })
    }

    /// Builds the re-route request for a reference, copying the original
    /// execution flags through untouched.
    fn build_run_request(
        &self,
        original: &Message,
        exec: &dyn_rt_jupyter_protocol::domain::ExecuteRequest,
        reference: &Reference,
    ) -> Result<Message, ReferenceRouterError> {
        let (code, cell_id) = match (&reference.code, &reference.notebook, &reference.cell_id) {
            (Some(code), _, _) => (code.clone(), exec.cell_id.clone().unwrap_or_default()),
            (None, Some(notebook), Some(cell_id)) => {
                let source = self.cell_source(notebook, cell_id)?;
                (source, cell_id.clone())
            }
            _ => {
                return Err(ReferenceRouterError::ResolveFailed {
                    message: "reference has neither inline code nor notebook+cell_id".to_string(),
                });
            }
        };
        Ok(Message {
            envelope: Envelope {
                header: new_header(
                    msg::EXECUTE_REQUEST,
                    &original.envelope.header.session,
                    &original.envelope.header.username,
                ),
                parent_header: None,
                metadata: original.envelope.metadata.clone(),
                content: box_reflect(entity_map! {
                    exec::CODE => code,
                    exec::CELL_ID => cell_id,
                    exec::SILENT => exec.silent,
                    exec::STORE_HISTORY => exec.store_history,
                    exec::USER_EXPRESSIONS => exec.user_expressions.clone(),
                    exec::ALLOW_STDIN => exec.allow_stdin,
                    exec::STOP_ON_ERROR => exec.stop_on_error,
                }),
                buffers: Vec::new(),
            },
            channel: Channel::Shell,
        })
    }

    /// Handles one `execute_request`: lookup -> reference -> resolve or run.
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

        let result: Result<KernelReply, ReferenceRouterError> = (|| {
            let (lookup, reference) = self.resolve_reference(&exec.code)?;
            if lookup.op == OP_RUN {
                let kernel_name = reference.kernel.clone().ok_or_else(|| {
                    ReferenceRouterError::ResolveFailed {
                        message: "reference has no kernel to run on".to_string(),
                    }
                })?;
                let run_request = self.build_run_request(request, &exec, &reference)?;
                return self
                    .router
                    .route(&kernel_name, run_request, ctx)
                    .map_err(|err| ReferenceRouterError::Adapter(err.to_string().into()));
            }
            // op = resolve: return the reference as the execute_result
            let result_msg = Message {
                envelope: reply_envelope(
                    &request.envelope,
                    msg::EXECUTE_RESULT,
                    box_reflect(entity_map! {
                        "execution_count" => self.execution_count + 1,
                        "data" => entity_map! {
                            "text/plain" => reference.to_map().reflect_stable_string(),
                        },
                        "metadata" => EntityMap::new(),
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
                        "execution_count" => self.execution_count + 1,
                        "user_expressions" => EntityMap::new(),
                    }),
                ),
                channel: Channel::Shell,
            };
            let mut broadcasts = Vec::new();
            if !exec.silent {
                broadcasts.push(result_msg);
            }
            Ok(KernelReply {
                reply: Some(reply),
                broadcasts,
            })
        })();

        self.execution_count += 1;
        self.interrupted = false;
        match result {
            Ok(mut reply) => {
                if exec.silent {
                    reply.broadcasts.clear();
                }
                Ok(reply)
            }
            Err(err) => {
                let mut broadcasts = Vec::new();
                if !exec.silent {
                    broadcasts.push(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::ERROR,
                            box_reflect(entity_map! {
                                "ename" => "ReferenceRouterError".to_string(),
                                "evalue" => err.to_string(),
                                "traceback" => Vec::<String>::new(),
                            }),
                        ),
                        channel: Channel::Iopub,
                    });
                }
                let reply = Message {
                    envelope: reply_envelope(
                        &request.envelope,
                        msg::EXECUTE_REPLY,
                        box_reflect(entity_map! {
                            "status" => "error".to_string(),
                            "execution_count" => self.execution_count,
                            "user_expressions" => EntityMap::new(),
                        }),
                    ),
                    channel: Channel::Shell,
                };
                Ok(KernelReply {
                    reply: Some(reply),
                    broadcasts,
                })
            }
        }
    }
}

impl KernelBackend for ReferenceRouterKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "reference-router-kernel".to_string(),
            language_info: LanguageInfo {
                name: "markdown".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                mimetype: "text/markdown".to_string(),
                file_extension: ".md".to_string(),
            },
            banner: format!(
                "reference-router-kernel: reference db types {:?}",
                self.registry.db_types()
            ),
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
                Ok(KernelReply {
                    reply: Some(Message {
                        envelope: reply_envelope(
                            &request.envelope,
                            msg::SHUTDOWN_REPLY,
                            box_reflect(entity_map! { "restart" => restart }),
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
                message: format!("reference-router-kernel does not handle msg_type: {other}"),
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
