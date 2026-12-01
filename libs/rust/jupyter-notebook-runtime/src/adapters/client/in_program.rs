//! The in-program client adapter (ADR 0018): implements the client-face
//! `KernelClient`/`ClientChannel` ports by driving a kernel-face
//! [`KernelBackend`] directly over the callback seam — the embedded
//! (fabric-lite) mode where client and kernel live in one process. A wire
//! client (WS/REST) is another adapter over the same ports.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;

use super::super::block_on::block_on;
use crate::domain::client::error::ClientError;
use crate::domain::client::ports::{ClientChannel, KernelClient};
use crate::domain::kernel::ports::{KernelBackend, MessageSink};
use crate::domain::models::ExecutionContext;
use crate::domain::wire::JupyterMessage;

/// A channel to an in-process backend: `send` drives `handle_request` with a
/// sink that logs every emitted frame and notifies subscribers.
pub struct InProgramChannel {
    backend: Rc<dyn KernelBackend>,
    ctx: ExecutionContext,
    log: Rc<RefCell<Vec<JupyterMessage>>>,
    listeners: Rc<RefCell<Vec<Rc<dyn Fn(JupyterMessage)>>>>,
    closed: Rc<RefCell<bool>>,
}

impl InProgramChannel {
    pub fn new(backend: Rc<dyn KernelBackend>, ctx: ExecutionContext) -> Self {
        InProgramChannel {
            backend,
            ctx,
            log: Rc::new(RefCell::new(Vec::new())),
            listeners: Rc::new(RefCell::new(Vec::new())),
            closed: Rc::new(RefCell::new(false)),
        }
    }

    /// The log of every frame the backend has emitted on this channel.
    pub fn log(&self) -> Rc<RefCell<Vec<JupyterMessage>>> {
        self.log.clone()
    }
}

struct ChannelSink {
    log: Rc<RefCell<Vec<JupyterMessage>>>,
    listeners: Rc<RefCell<Vec<Rc<dyn Fn(JupyterMessage)>>>>,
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
    backend: Rc<dyn KernelBackend>,
    ctx: ExecutionContext,
}

impl InProgramClient {
    pub fn new(backend: Rc<dyn KernelBackend>, ctx: ExecutionContext) -> Self {
        InProgramClient { backend, ctx }
    }
}

#[async_trait(?Send)]
impl KernelClient for InProgramClient {
    async fn connect_channels(
        &self,
        _kernel_id: &str,
    ) -> Result<Box<dyn ClientChannel>, ClientError> {
        Ok(Box::new(InProgramChannel::new(
            self.backend.clone(),
            self.ctx.clone(),
        )))
    }

    async fn interrupt_kernel(&self, _id: &str) -> Result<(), ClientError> {
        block_on(self.backend.interrupt()).map_err(|e| ClientError::SendFailed(format!("{e}")))
    }

    async fn restart_kernel(&self, _id: &str) -> Result<(), ClientError> {
        block_on(self.backend.shutdown(true)).map_err(|e| ClientError::SendFailed(format!("{e}")))
    }

    async fn shutdown_kernel(&self, _id: &str) -> Result<(), ClientError> {
        block_on(self.backend.shutdown(false)).map_err(|e| ClientError::SendFailed(format!("{e}")))
    }
}
