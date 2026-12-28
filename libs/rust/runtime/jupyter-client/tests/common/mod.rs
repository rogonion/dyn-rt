//! Shared helpers for the jupyter-client test suites (ADR 0009): a stub
//! provisioner (re-declared here to keep this crate's tests independent of
//! jupyter-server's test internals) plus the shared nbformat fixtures.

use async_trait::async_trait;
use std::sync::Mutex;

use dyn_rt_jupyter_protocol::application::reply_envelope;
use dyn_rt_jupyter_protocol::domain::msg;
use dyn_rt_jupyter_protocol::domain::{Channel, Message};
use dyn_rt_jupyter_server::domain::server::{
    ExecutionContext, KernelBackend, KernelInfo, KernelProvisioner, KernelReply, KernelSpec,
    LanguageInfo,
};
use dyn_rt_jupyter_server::error::ServerError;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};

/// Reads a shared fixture from `libs/testdata/nbformat/` (ADR 0004 tier 2).
#[allow(dead_code)]
pub fn testdata(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nbformat/");
    std::fs::read_to_string(format!("{path}{name}")).expect("testdata file")
}

/// A stub kernel: answers execute_request with one stream broadcast + ok reply.
pub struct StubKernel {
    pub handled: Mutex<Vec<String>>,
}

impl StubKernel {
    pub fn new() -> Self {
        StubKernel {
            handled: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait(?Send)]
impl KernelBackend for StubKernel {
    fn info(&self) -> KernelInfo {
        KernelInfo {
            protocol_version: dyn_rt_jupyter_protocol::domain::PROTOCOL_VERSION.to_string(),
            implementation: "stub-kernel".to_string(),
            language_info: LanguageInfo {
                name: "stub".to_string(),
                version: "0.1".to_string(),
                mimetype: "text/plain".to_string(),
                file_extension: ".stub".to_string(),
            },
            banner: "stub kernel".to_string(),
        }
    }

    async fn handle(
        &mut self,
        request: &Message,
        _ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        self.handled
            .lock()
            .expect("handled lock")
            .push(request.envelope.header.msg_type.clone());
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
        let stream = Message {
            envelope: reply_envelope(
                &request.envelope,
                msg::STREAM,
                box_reflect(entity_map! {
                    "name" => "stdout".to_string(),
                    "text" => "stub output\n".to_string(),
                }),
            ),
            channel: Channel::Iopub,
        };
        Ok(KernelReply {
            reply: Some(reply),
            broadcasts: vec![stream],
        })
    }

    async fn interrupt(&mut self) -> Result<(), ServerError> {
        Ok(())
    }

    async fn shutdown(&mut self, _restart: bool) -> Result<(), ServerError> {
        Ok(())
    }
}

/// Provisioner launching StubKernels for the given spec names.
pub struct StubProvisioner {
    pub specs: Vec<KernelSpec>,
}

impl StubProvisioner {
    pub fn new(names: &[&str]) -> Self {
        StubProvisioner {
            specs: names
                .iter()
                .map(|name| KernelSpec {
                    name: name.to_string(),
                    display_name: format!("Stub {name}"),
                    language: "stub".to_string(),
                    metadata: EntityMap::new(),
                })
                .collect(),
        }
    }
}

#[async_trait(?Send)]
impl KernelProvisioner for StubProvisioner {
    fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        Ok(self.specs.clone())
    }

    async fn launch(
        &self,
        kernel_name: &str,
        _metadata: Option<EntityMap>,
    ) -> Result<Box<dyn KernelBackend>, ServerError> {
        if self.specs.iter().any(|s| s.name == kernel_name) {
            Ok(Box::new(StubKernel::new()))
        } else {
            Err(ServerError::UnknownKernel {
                name: kernel_name.to_string(),
            })
        }
    }
}
