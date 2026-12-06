//! jupyter-client application, client subdomain (ADR 0019): the high-level
//! `JupyterClient` lives directly in this module.

//! The high-level jupyter client (ADR 0019): session/contents/kernel calls plus
//! `execute` over a channel — all protocol messages built here, all transport
//! behind the [`ClientTransport`] port.

use dyn_rt_jupyter_protocol::application::{execute_request, kernel_info_request};
use dyn_rt_jupyter_protocol::domain::{Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelModel,
    PatchSessionRequest, SessionModel,
};

use crate::domain::client::ClientTransport;
use crate::error::ClientError;

/// The result of one `execute_request`: the shell reply plus the iopub
/// broadcasts (status/outputs) in order.
#[derive(Debug)]
pub struct ExecuteOutcome {
    pub reply: Message,
    pub outputs: Vec<Message>,
}

/// A general-purpose jupyter client over any [`ClientTransport`].
pub struct JupyterClient<T: ClientTransport> {
    transport: T,
    session: String,
    username: String,
}

impl<T: ClientTransport> JupyterClient<T> {
    pub fn new(transport: T, session: &str, username: &str) -> Self {
        JupyterClient {
            transport,
            session: session.to_string(),
            username: username.to_string(),
        }
    }

    fn ctx(&self, session_id: &str) -> ExecutionContext {
        ExecutionContext {
            session_id: session_id.to_string(),
            notebook_metadata: None,
            cell_metadata: None,
        }
    }

    // -- sessions / contents / kernels (REST-ish surface) --

    pub fn open_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ClientError> {
        self.transport.create_session(CreateSessionRequest {
            path: path.to_string(),
            kernel_name,
            notebook_metadata: None,
        })
    }

    pub fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        self.transport.get_session(id)
    }

    pub fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        self.transport.update_session(id, patch)
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        self.transport.list_sessions()
    }

    pub fn close_session(&self, id: &str) -> Result<(), ClientError> {
        self.transport.delete_session(id)
    }

    pub fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        self.transport.get_contents(path, content)
    }

    pub fn save_contents(
        &self,
        path: &str,
        model: ContentModel,
    ) -> Result<ContentModel, ClientError> {
        self.transport.save_contents(path, model)
    }

    pub fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        self.transport.create_untitled(path, ext, file_type)
    }

    pub fn checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        self.transport.create_checkpoint(path)
    }

    pub fn kernel_specs(
        &self,
    ) -> Result<Vec<dyn_rt_jupyter_server::domain::server::KernelSpec>, ClientError> {
        self.transport.list_kernel_specs()
    }

    pub fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        self.transport.list_kernels()
    }

    pub fn interrupt(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.interrupt_kernel(kernel_id)
    }

    pub fn shutdown(&self, kernel_id: &str) -> Result<(), ClientError> {
        self.transport.shutdown_kernel(kernel_id)
    }

    // -- wire messages --

    /// kernel_info_request → kernel_info_reply (direct dispatch, no channel).
    pub fn kernel_info(&self, kernel_id: &str) -> Result<Message, ClientError> {
        let req = kernel_info_request(&self.session, &self.username);
        self.transport
            .dispatch(kernel_id, req, &self.ctx(""))
            .and_then(|reply| {
                reply.ok_or_else(|| ClientError::NoReply {
                    msg_type: msg::KERNEL_INFO_REPLY.to_string(),
                })
            })
    }

    /// Executes one cell over a fresh channel connection: sends
    /// `execute_request`, dispatches the inbox, and collects the iopub
    /// broadcasts (busy … outputs … idle) plus the execute_reply.
    pub fn execute(
        &self,
        kernel_id: &str,
        code: &str,
        cell_id: &str,
        session_id: &str,
    ) -> Result<ExecuteOutcome, ClientError> {
        let bus = self.transport.connect(kernel_id)?;
        let request = execute_request(code, cell_id, &self.session, &self.username);
        self.transport.send(kernel_id, request)?;
        let reply = self
            .transport
            .dispatch_pending(kernel_id, &self.ctx(session_id))?
            .ok_or_else(|| ClientError::NoReply {
                msg_type: msg::EXECUTE_REPLY.to_string(),
            })?;
        let mut outputs = Vec::new();
        while let Ok(msg) = bus.outgoing_rx.try_recv() {
            outputs.push(msg);
        }
        Ok(ExecuteOutcome { reply, outputs })
    }
}
