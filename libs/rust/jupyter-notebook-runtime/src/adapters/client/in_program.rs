//! The in-program client adapter (ADR 0018), in two modes over the SAME
//! client-face ports:
//! - `InProgramClient::new(backend, ctx)` — DIRECT mode: drives a kernel-face
//!   [`KernelBackend`] over the callback seam (client and kernel in one
//!   process, no server in between).
//! - `InProgramClient::over_server(server)` — FULL PIPELINE mode: talks to a
//!   [`ComposedServer`] through its server-hub ports, so frames flow
//!   client → server (contents/sessions/extensions/cell location) → kernel.
//!
//! A wire client (VS Code over WS/REST) is another adapter over the same ports.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;

use super::super::block_on::block_on;
use crate::adapters::server::composed::ComposedServer;
use crate::domain::client::error::ClientError;
use crate::domain::client::ports::{ClientChannel, ContentsClient, KernelClient, SessionClient};
use crate::domain::kernel::ports::{KernelBackend, MessageSink};
use crate::domain::models::{
    ContentModel, ContentType, CreateSessionRequest, ExecutionContext, SessionModel,
};
use crate::domain::server::ports::{
    ChannelConnection, ContentsService, KernelManager, SessionManager,
};
use crate::domain::wire::JupyterMessage;

type ListenerList = Rc<RefCell<Vec<Rc<dyn Fn(JupyterMessage)>>>>;
type MessageLog = Rc<RefCell<Vec<JupyterMessage>>>;

/// A channel to an in-process backend: `send` drives `handle_request` with a
/// sink that logs every emitted frame and notifies subscribers.
pub struct InProgramChannel {
    backend: Rc<dyn KernelBackend>,
    log: MessageLog,
    listeners: ListenerList,
    closed: Rc<RefCell<bool>>,
}

impl InProgramChannel {
    pub fn new(backend: Rc<dyn KernelBackend>, _ctx: ExecutionContext) -> Self {
        InProgramChannel {
            backend,
            log: Rc::new(RefCell::new(Vec::new())),
            listeners: Rc::new(RefCell::new(Vec::new())),
            closed: Rc::new(RefCell::new(false)),
        }
    }

    /// The log of every frame the backend has emitted on this channel.
    pub fn log(&self) -> MessageLog {
        self.log.clone()
    }
}

struct ChannelSink {
    log: MessageLog,
    listeners: ListenerList,
}

impl MessageSink for ChannelSink {
    fn emit(&self, msg: JupyterMessage) {
        self.log.borrow_mut().push(msg.clone());
        for listener in self.listeners.borrow().iter() {
            listener(msg.clone());
        }
    }
}

#[async_trait(?Send)]
impl ClientChannel for InProgramChannel {
    async fn send(&self, msg: JupyterMessage, ctx: &ExecutionContext) -> Result<(), ClientError> {
        if *self.closed.borrow() {
            return Err(ClientError::Closed("channel closed".to_string()));
        }
        let sink = ChannelSink {
            log: self.log.clone(),
            listeners: self.listeners.clone(),
        };
        // the ports are ?Send boxed futures; in-program we drive them directly
        let result = block_on(self.backend.handle_request(msg, ctx, &sink));
        result.map_err(|e| ClientError::SendFailed(format!("{e}")))
    }

    fn subscribe(&self, listener: Rc<dyn Fn(JupyterMessage)>) -> Rc<dyn Fn()> {
        let id = listener.clone();
        self.listeners.borrow_mut().push(listener);
        let listeners = self.listeners.clone();
        Rc::new(move || {
            listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, &id));
        })
    }

    fn close(&self) {
        *self.closed.borrow_mut() = true;
    }
}

/// An in-program `KernelClient` over one backend.
pub struct InProgramClient {
    mode: ClientMode,
}

enum ClientMode {
    /// Direct client↔kernel (no server in between).
    Direct {
        backend: Rc<dyn KernelBackend>,
        ctx: ExecutionContext,
    },
    /// Full client↔server↔kernel pipeline through a composed server hub.
    Server { server: Rc<ComposedServer> },
}

impl InProgramClient {
    pub fn new(backend: Rc<dyn KernelBackend>, ctx: ExecutionContext) -> Self {
        InProgramClient {
            mode: ClientMode::Direct { backend, ctx },
        }
    }

    /// Full-pipeline mode: this client drives a [`ComposedServer`]'s hub ports.
    pub fn over_server(server: Rc<ComposedServer>) -> Self {
        InProgramClient {
            mode: ClientMode::Server { server },
        }
    }
}

/// A client-face channel over a server-hub channel connection.
struct ServerChannel {
    inner: Box<dyn ChannelConnection>,
}

#[async_trait(?Send)]
impl ClientChannel for ServerChannel {
    async fn send(&self, msg: JupyterMessage, ctx: &ExecutionContext) -> Result<(), ClientError> {
        self.inner
            .send(msg, ctx)
            .await
            .map_err(|e| ClientError::SendFailed(format!("{e}")))
    }

    fn subscribe(&self, listener: Rc<dyn Fn(JupyterMessage)>) -> Rc<dyn Fn()> {
        self.inner.subscribe(listener)
    }

    fn close(&self) {
        self.inner.close()
    }
}

#[async_trait(?Send)]
impl KernelClient for InProgramClient {
    async fn connect_channels(
        &self,
        kernel_id: &str,
    ) -> Result<Box<dyn ClientChannel>, ClientError> {
        match &self.mode {
            ClientMode::Direct { backend, ctx } => Ok(Box::new(InProgramChannel::new(
                backend.clone(),
                ctx.clone(),
            ))),
            ClientMode::Server { server } => Ok(Box::new(ServerChannel {
                inner: server
                    .connect_channels(kernel_id)
                    .await
                    .map_err(|e| ClientError::SendFailed(format!("{e}")))?,
            })),
        }
    }

    async fn interrupt_kernel(&self, id: &str) -> Result<(), ClientError> {
        match &self.mode {
            ClientMode::Direct { backend, .. } => {
                block_on(backend.interrupt()).map_err(|e| ClientError::SendFailed(format!("{e}")))
            }
            ClientMode::Server { server } => server
                .interrupt_kernel(id)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
        }
    }

    async fn restart_kernel(&self, id: &str) -> Result<(), ClientError> {
        match &self.mode {
            ClientMode::Direct { backend, .. } => block_on(backend.shutdown(true))
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Server { server } => server
                .restart_kernel(id)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
        }
    }

    async fn shutdown_kernel(&self, id: &str) -> Result<(), ClientError> {
        match &self.mode {
            ClientMode::Direct { backend, .. } => block_on(backend.shutdown(false))
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Server { server } => server
                .shutdown_kernel(id)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
        }
    }
}

#[async_trait(?Send)]
impl ContentsClient for InProgramClient {
    async fn get(
        &self,
        path: &str,
        content: bool,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ClientError> {
        match &self.mode {
            ClientMode::Server { server } => server
                .get(path, content, file_type)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Direct { .. } => Err(ClientError::Unsupported(
                "contents ops need over_server mode".to_string(),
            )),
        }
    }

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ClientError> {
        match &self.mode {
            ClientMode::Server { server } => server
                .save(path, model)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Direct { .. } => Err(ClientError::Unsupported(
                "contents ops need over_server mode".to_string(),
            )),
        }
    }
}

#[async_trait(?Send)]
impl SessionClient for InProgramClient {
    async fn create_or_get_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionModel, ClientError> {
        match &self.mode {
            ClientMode::Server { server } => server
                .create_or_get_session(req)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Direct { .. } => Err(ClientError::Unsupported(
                "session ops need over_server mode".to_string(),
            )),
        }
    }

    async fn get_session(&self, id: &str) -> Result<SessionModel, ClientError> {
        match &self.mode {
            ClientMode::Server { server } => server
                .get_session(id)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Direct { .. } => Err(ClientError::Unsupported(
                "session ops need over_server mode".to_string(),
            )),
        }
    }

    async fn delete_session(&self, id: &str) -> Result<(), ClientError> {
        match &self.mode {
            ClientMode::Server { server } => server
                .delete_session(id)
                .await
                .map_err(|e| ClientError::SendFailed(format!("{e}"))),
            ClientMode::Direct { .. } => Err(ClientError::Unsupported(
                "session ops need over_server mode".to_string(),
            )),
        }
    }
}
