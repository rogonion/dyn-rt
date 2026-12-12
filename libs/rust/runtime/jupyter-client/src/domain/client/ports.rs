//! jupyter-client domain, client side: the transport port — how the client
//! reaches a jupyter server. The in-process adapter drives `dyn-rt-jupyter-server`
//! directly; a wire (WS/REST/ZMQ) adapter later implements the same port.

use std::sync::Arc;

use dyn_rt_jupyter_protocol::application::{execute_request, kernel_info_request};
use dyn_rt_jupyter_protocol::domain::{Message, msg};
use dyn_rt_jupyter_server::domain::server::{
    Checkpoint, ContentModel, CreateSessionRequest, ExecutionContext, KernelChannelBus,
    KernelModel, KernelSpec, PatchSessionRequest, SessionModel,
};

use crate::error::ClientError;

/// The result of one `execute_request`: the shell reply plus the iopub
/// broadcasts (status/outputs) in order.
#[derive(Debug)]
pub struct ExecuteOutcome {
    pub reply: Message,
    pub outputs: Vec<Message>,
}

/// PORT: the server access a client talks to. Mirrors the jupyter server
/// surface: REST-ish operations (sessions, contents, kernels) plus the
/// channel connection for wire messages.
pub trait ClientTransport {
    // -- sessions (POST/GET/DELETE /api/sessions) --
    fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError>;
    fn get_session(&self, id: &str) -> Result<SessionModel, ClientError>;
    fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError>;
    fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError>;
    fn delete_session(&self, id: &str) -> Result<(), ClientError>;

    // -- contents (GET/PUT/POST/DELETE /api/contents/{path}) --
    fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError>;
    fn save_contents(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError>;
    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError>;
    fn rename_contents(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ClientError>;
    fn delete_contents(&self, path: &str) -> Result<(), ClientError>;
    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError>;

    // -- kernels (GET/POST/DELETE /api/kernels, /api/kernelspecs) --
    fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError>;
    fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError>;
    fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError>;
    fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError>;
    fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError>;

    // -- channels (WS /api/kernels/{id}/channels) --
    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError>;
    /// Sends one message into the kernel's request inbox (the client->kernel
    /// channel end).
    fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError>;
    /// Dispatches one message directly (no inbox), returning the shell/control
    /// reply if any. Broadcasts flow to the channel listeners from `connect`.
    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError>;
    /// Dispatches all pending inbox messages, returning the last reply.
    fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError>;
}

/// PORT (composite, ADR 0024): what it means to BE a jupyter client — a
/// [`ClientTransport`] plus the client identity (session/username used to sign
/// outgoing envelopes), with the high-level operations as DEFAULT methods over
/// the transport. The transport port stays the only inner seam: any transport
/// becomes a full client via `impl Client for MyTransport { fn session… }`.
pub trait Client: ClientTransport {
    /// This client's session id (envelope `header.session`).
    fn session(&self) -> &str;

    /// This client's username (envelope `header.username`).
    fn username(&self) -> &str;

    /// The execution context handed to dispatch calls for `session_id`.
    fn ctx(&self, session_id: &str) -> ExecutionContext {
        ExecutionContext {
            session_id: session_id.to_string(),
            notebook_metadata: None,
            cell_metadata: None,
        }
    }

    /// `POST /api/sessions`: open (or get) a session binding a notebook path to
    /// a kernel. The server resolves the kernel from the notebook's kernelspec
    /// metadata when `kernel_name` is `None`.
    fn open_session(
        &self,
        path: &str,
        kernel_name: Option<String>,
    ) -> Result<SessionModel, ClientError> {
        self.create_session(CreateSessionRequest {
            path: path.to_string(),
            kernel_name,
            notebook_metadata: None,
        })
    }

    /// kernel_info_request → kernel_info_reply (direct dispatch, no channel).
    fn kernel_info(&self, kernel_id: &str) -> Result<Message, ClientError> {
        let req = kernel_info_request(self.session(), self.username());
        self.dispatch(kernel_id, req, &self.ctx(""))?
            .ok_or_else(|| ClientError::NoReply {
                msg_type: msg::KERNEL_INFO_REPLY.to_string(),
            })
    }

    /// Executes one cell over a fresh channel connection: sends
    /// `execute_request`, dispatches the inbox, and collects the iopub
    /// broadcasts (busy … outputs … idle) plus the execute_reply.
    fn execute(
        &self,
        kernel_id: &str,
        code: &str,
        cell_id: &str,
        session_id: &str,
    ) -> Result<ExecuteOutcome, ClientError> {
        let bus = self.connect(kernel_id)?;
        let request = execute_request(code, cell_id, self.session(), self.username());
        self.send(kernel_id, request)?;
        let reply = self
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

// Forwarding impls over Arc: a shared `Arc<dyn Client>` (or
// `Arc<dyn ClientTransport>`) is itself a full port, so composition roots
// (the dyn-rt-stack, validator/converter drivers) can hold the client behind
// one handle and still swap the transport or the whole client (ADR 0024).

impl<T: ClientTransport + ?Sized> ClientTransport for Arc<T> {
    fn create_session(&self, req: CreateSessionRequest) -> Result<SessionModel, ClientError> {
        (**self).create_session(req)
    }

    fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        (**self).get_session(id)
    }

    fn list_sessions(&self) -> Result<Vec<SessionModel>, ClientError> {
        (**self).list_sessions()
    }

    fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        (**self).update_session(id, patch)
    }

    fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        (**self).delete_session(id)
    }

    fn get_contents(&self, path: &str, content: bool) -> Result<ContentModel, ClientError> {
        (**self).get_contents(path, content)
    }

    fn save_contents(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError> {
        (**self).save_contents(path, model)
    }

    fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ClientError> {
        (**self).create_untitled(path, ext, file_type)
    }

    fn rename_contents(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ClientError> {
        (**self).rename_contents(old_path, new_path)
    }

    fn delete_contents(&self, path: &str) -> Result<(), ClientError> {
        (**self).delete_contents(path)
    }

    fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ClientError> {
        (**self).create_checkpoint(path)
    }

    fn list_kernel_specs(&self) -> Result<Vec<KernelSpec>, ClientError> {
        (**self).list_kernel_specs()
    }

    fn start_kernel(&self, name: &str) -> Result<KernelModel, ClientError> {
        (**self).start_kernel(name)
    }

    fn list_kernels(&self) -> Result<Vec<KernelModel>, ClientError> {
        (**self).list_kernels()
    }

    fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        (**self).interrupt_kernel(id)
    }

    fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        (**self).shutdown_kernel(id)
    }

    fn connect(&self, kernel_id: &str) -> Result<KernelChannelBus, ClientError> {
        (**self).connect(kernel_id)
    }

    fn send(&self, kernel_id: &str, msg: Message) -> Result<(), ClientError> {
        (**self).send(kernel_id, msg)
    }

    fn dispatch(
        &self,
        kernel_id: &str,
        msg: Message,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        (**self).dispatch(kernel_id, msg, ctx)
    }

    fn dispatch_pending(
        &self,
        kernel_id: &str,
        ctx: &ExecutionContext,
    ) -> Result<Option<Message>, ClientError> {
        (**self).dispatch_pending(kernel_id, ctx)
    }
}

impl<T: Client + ?Sized> Client for Arc<T> {
    fn session(&self) -> &str {
        (**self).session()
    }

    fn username(&self) -> &str {
        (**self).username()
    }
}
