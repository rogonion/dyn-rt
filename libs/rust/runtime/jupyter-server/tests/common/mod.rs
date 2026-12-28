//! Shared helpers for the jupyter-server test suites (ADR 0009): a stub kernel
//! + provisioner, message builders, and the shared nbformat fixtures.
#![allow(dead_code)] // shared helpers: not every suite uses every helper

use std::sync::Mutex;

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::application::new_header;
use dyn_rt_jupyter_protocol::domain::{Channel, Envelope, Message, msg};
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

/// A stub kernel: records the msg_types it handled; answers execute_request
/// with one stream broadcast + an ok execute_reply.
pub struct StubKernel {
    pub handled: Mutex<Vec<String>>,
    pub interrupted: Mutex<bool>,
    pub shutdowns: Mutex<Vec<bool>>,
}

impl StubKernel {
    pub fn new() -> Self {
        StubKernel {
            handled: Mutex::new(Vec::new()),
            interrupted: Mutex::new(false),
            shutdowns: Mutex::new(Vec::new()),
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
        let reply_content = entity_map! {
            "status" => "ok".to_string(),
            "execution_count" => 1i64,
            "user_expressions" => EntityMap::new(),
        };
        let reply = Message {
            envelope: dyn_rt_jupyter_protocol::application::reply_envelope(
                &request.envelope,
                msg::EXECUTE_REPLY,
                box_reflect(reply_content),
            ),
            channel: Channel::Shell,
        };
        let stream = Message {
            envelope: dyn_rt_jupyter_protocol::application::reply_envelope(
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
        *self.interrupted.lock().expect("interrupt lock") = true;
        Ok(())
    }

    async fn shutdown(&mut self, restart: bool) -> Result<(), ServerError> {
        self.shutdowns.lock().expect("shutdowns lock").push(restart);
        Ok(())
    }
}

/// A provisioner that launches StubKernels for the specs it was given.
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
        _notebook_metadata: Option<EntityMap>,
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

/// Builds a shell `execute_request` message with the given code/cell_id.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn execute_request(code: &str, cell_id: &str) -> Message {
    let content = entity_map! {
        "code" => code.to_string(),
        "cell_id" => cell_id.to_string(),
        "silent" => false,
        "store_history" => true,
        "allow_stdin" => true,
        "stop_on_error" => true,
        "user_expressions" => EntityMap::new(),
    };
    Message {
        envelope: Envelope {
            header: new_header(msg::EXECUTE_REQUEST, "session-test", "tester"),
            parent_header: None,
            metadata: EntityMap::new(),
            content: box_reflect(content),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// Builds a shell `kernel_info_request` message.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn kernel_info_request() -> Message {
    Message {
        envelope: Envelope {
            header: new_header(msg::KERNEL_INFO_REQUEST, "session-test", "tester"),
            parent_header: None,
            metadata: EntityMap::new(),
            content: box_reflect(EntityMap::new()),
            buffers: Vec::new(),
        },
        channel: Channel::Shell,
    }
}

/// A default execution context for tests.
#[allow(dead_code)] // shared helper: not every suite target uses it
pub fn test_ctx(session_id: &str) -> ExecutionContext {
    ExecutionContext {
        session_id: session_id.to_string(),
        notebook_metadata: None,
        cell_metadata: None,
    }
}
