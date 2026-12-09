//! Default in-process KernelManager (ADR 0019): a registry of running kernels
//! backed by a provisioner, with per-kernel channel listeners (the outgoing
//! broadcast side of `KernelChannelBus`). Not `Send`/`Sync` (Reflect values
//! are not `Send`) — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_protocol::application::{new_msg_id, system_date_iso8601};
use dyn_rt_jupyter_protocol::domain::Message;
use dyn_rt_reflect::EntityMap;

use crate::domain::server::{
    ExecutionContext, KernelBackend, KernelChannelBus, KernelManager, KernelModel,
    KernelProvisioner, KernelReply, KernelSpec,
};
use crate::error::ServerError;

/// A running kernel: model + backend + the channel ends (requests inbox and
/// broadcast listeners).
pub struct ActiveKernel {
    pub model: KernelModel,
    pub backend: Box<dyn KernelBackend>,
    /// Client->kernel request channel: the server reads `inbox_rx`, clients
    /// hold clones of `inbox_tx`.
    pub inbox_rx: mpsc::Receiver<Message>,
    pub inbox_tx: mpsc::Sender<Message>,
    /// Broadcast listeners (kernel->client channel senders).
    listeners: Vec<mpsc::Sender<Message>>,
}

/// Registry of running kernels + the provisioner used to launch them. `Clone`
/// shares the registry (Arc inside), so the composed server and its session
/// manager manage the same kernels.
#[derive(Clone)]
pub struct DefaultKernelManager {
    provisioner: Arc<dyn KernelProvisioner>,
    kernels: Arc<Mutex<HashMap<String, ActiveKernel>>>,
    /// spec name -> kernel id, for start-or-get dispatch by name
    by_name: Arc<Mutex<HashMap<String, String>>>,
}

impl DefaultKernelManager {
    pub fn new(provisioner: Box<dyn KernelProvisioner>) -> Self {
        DefaultKernelManager {
            provisioner: Arc::from(provisioner),
            kernels: Arc::new(Mutex::new(HashMap::new())),
            by_name: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// The provisioner in use (spec listing).
    pub fn provisioner(&self) -> &dyn KernelProvisioner {
        self.provisioner.as_ref()
    }

    /// Broadcasts a message to all channel listeners of a kernel.
    pub fn broadcast(&self, kernel_id: &str, msg: Message) {
        let mut kernels = self.kernels.lock().expect("kernels lock");
        if let Some(active) = kernels.get_mut(kernel_id) {
            active.listeners.retain(|tx| tx.send(msg.clone()).is_ok());
            active.model.connections = active.listeners.len();
        }
    }

    /// Dispatches one client message to the kernel: wraps execution requests in
    /// busy/idle status broadcasts, invokes the backend, forwards the reply.
    /// The kernel is taken OUT of the registry while its backend runs, so a
    /// backend that re-enters the manager (e.g. the md-router-kernel proxying to
    /// another kernel) cannot deadlock on the registry lock.
    pub fn dispatch(
        &self,
        kernel_id: &str,
        request: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let mut active = {
            let mut kernels = self.kernels.lock().expect("kernels lock");
            kernels
                .remove(kernel_id)
                .ok_or_else(|| ServerError::NotFound {
                    what: "kernel",
                    id: kernel_id.to_string(),
                })?
        };
        let result = Self::dispatch_active(&mut active, request, ctx);
        self.kernels
            .lock()
            .expect("kernels lock")
            .insert(kernel_id.to_string(), active);
        result
    }

    /// The dispatch body over a checked-out kernel (registry lock NOT held).
    fn dispatch_active(
        active: &mut ActiveKernel,
        request: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        active.model.last_activity = system_date_iso8601();
        // kernel_info_request is answered by the server from the backend's
        // static info, without invoking the backend (protocol convention)
        if request.envelope.header.msg_type
            == dyn_rt_jupyter_protocol::domain::msg::KERNEL_INFO_REQUEST
        {
            let reply = super::dispatch::kernel_info_reply(&request, &active.backend.info());
            return Ok(KernelReply {
                reply: Some(reply),
                broadcasts: Vec::new(),
            });
        }
        let is_execute = request.envelope.header.msg_type
            == dyn_rt_jupyter_protocol::domain::msg::EXECUTE_REQUEST;
        if is_execute {
            active.model.execution_state = "busy".to_string();
            let busy = super::dispatch::status_message(&request, "busy");
            active.listeners.retain(|tx| tx.send(busy.clone()).is_ok());
        }
        let reply = active.backend.handle(&request, ctx)?;
        // deliver the backend's broadcasts to listeners, in order
        for msg in &reply.broadcasts {
            active.listeners.retain(|tx| tx.send(msg.clone()).is_ok());
        }
        if is_execute {
            let idle = super::dispatch::status_message(&request, "idle");
            active.listeners.retain(|tx| tx.send(idle.clone()).is_ok());
            active.model.execution_state = "idle".to_string();
        }
        Ok(reply)
    }
}

impl KernelManager for DefaultKernelManager {
    fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, ServerError> {
        let backend = self.provisioner.launch(name, notebook_metadata)?;
        let model = KernelModel {
            id: new_msg_id(),
            name: name.to_string(),
            last_activity: system_date_iso8601(),
            execution_state: "idle".to_string(),
            connections: 0,
        };
        let (inbox_tx, inbox_rx) = mpsc::channel();
        let active = ActiveKernel {
            model: model.clone(),
            backend,
            inbox_rx,
            inbox_tx,
            listeners: Vec::new(),
        };
        self.kernels
            .lock()
            .expect("kernels lock")
            .insert(model.id.clone(), active);
        self.by_name
            .lock()
            .expect("by_name lock")
            .insert(name.to_string(), model.id.clone());
        Ok(model)
    }

    fn get_kernel(&self, id: &str) -> Result<KernelModel, ServerError> {
        self.kernels
            .lock()
            .expect("kernels lock")
            .get(id)
            .map(|a| a.model.clone())
            .ok_or_else(|| ServerError::NotFound {
                what: "kernel",
                id: id.to_string(),
            })
    }

    fn list_kernels(&self) -> Result<Vec<KernelModel>, ServerError> {
        Ok(self
            .kernels
            .lock()
            .expect("kernels lock")
            .values()
            .map(|a| a.model.clone())
            .collect())
    }

    fn interrupt_kernel(&self, id: &str) -> Result<(), ServerError> {
        let mut kernels = self.kernels.lock().expect("kernels lock");
        let active = kernels.get_mut(id).ok_or_else(|| ServerError::NotFound {
            what: "kernel",
            id: id.to_string(),
        })?;
        active.backend.interrupt()
    }

    fn restart_kernel(&self, id: &str) -> Result<(), ServerError> {
        let mut kernels = self.kernels.lock().expect("kernels lock");
        let active = kernels.get_mut(id).ok_or_else(|| ServerError::NotFound {
            what: "kernel",
            id: id.to_string(),
        })?;
        let name = active.model.name.clone();
        active.backend.shutdown(true)?;
        // re-launch a fresh backend under the same id
        let backend = self.provisioner.launch(&name, None)?;
        active.backend = backend;
        active.model.execution_state = "idle".to_string();
        active.model.last_activity = system_date_iso8601();
        Ok(())
    }

    fn shutdown_kernel(&self, id: &str) -> Result<(), ServerError> {
        let mut kernels = self.kernels.lock().expect("kernels lock");
        let mut active = kernels.remove(id).ok_or_else(|| ServerError::NotFound {
            what: "kernel",
            id: id.to_string(),
        })?;
        self.by_name
            .lock()
            .expect("by_name lock")
            .remove(&active.model.name);
        active.backend.shutdown(false)
    }

    fn connect_channels(&self, id: &str) -> Result<KernelChannelBus, ServerError> {
        let mut kernels = self.kernels.lock().expect("kernels lock");
        let active = kernels.get_mut(id).ok_or_else(|| ServerError::NotFound {
            what: "kernel",
            id: id.to_string(),
        })?;
        let (outgoing_tx, outgoing_rx) = mpsc::channel();
        active.listeners.push(outgoing_tx);
        active.model.connections = active.listeners.len();
        Ok(KernelChannelBus {
            incoming_tx: active.inbox_tx.clone(),
            outgoing_rx,
        })
    }
}

impl DefaultKernelManager {
    /// Sends one client request into the kernel's inbox (the client->kernel
    /// channel end, shared by all connections).
    pub fn send_request(&self, kernel_id: &str, msg: Message) -> Result<(), ServerError> {
        let kernels = self.kernels.lock().expect("kernels lock");
        let active = kernels
            .get(kernel_id)
            .ok_or_else(|| ServerError::NotFound {
                what: "kernel",
                id: kernel_id.to_string(),
            })?;
        active
            .inbox_tx
            .send(msg)
            .map_err(|e| ServerError::Adapter(e.to_string().into()))
    }

    /// The kernelspecs the provisioner offers.
    pub fn list_specs(&self) -> Result<Vec<KernelSpec>, ServerError> {
        self.provisioner.list_specs()
    }

    /// Start-or-get: returns the id of the running kernel of spec `name`,
    /// launching it first when needed.
    pub fn kernel_id_for_name(&self, name: &str) -> Result<String, ServerError> {
        if let Some(id) = self
            .by_name
            .lock()
            .expect("by_name lock")
            .get(name)
            .cloned()
        {
            // The mapped kernel may be checked out of the registry right now
            // (dispatch removes it for the duration of handle) — a middleware
            // proxy hop re-entering the same spec name must NOT fail: start a
            // fresh instance for it (the stamp chain is the loop guard).
            let present = self.kernels.lock().expect("kernels lock").contains_key(&id);
            if present {
                return Ok(id);
            }
        }
        let model = self.start_kernel(name, None)?;
        Ok(model.id)
    }

    /// Routes one client message to the kernel of spec `name` (starting it if
    /// needed) — the server-side half of md-router-kernel proxying: the downstream
    /// kernel is a normal server kernel, dispatched exactly like a
    /// session-bound one.
    pub fn dispatch_by_name(
        &self,
        name: &str,
        request: Message,
        ctx: &ExecutionContext,
    ) -> Result<KernelReply, ServerError> {
        let id = self.kernel_id_for_name(name)?;
        self.dispatch(&id, request, ctx)
    }

    /// Drains pending client requests from a kernel's inbox (the in-process
    /// server loop: read requests here, dispatch each, deliver replies).
    pub fn poll_inbox(&self, kernel_id: &str) -> Result<Vec<Message>, ServerError> {
        let kernels = self.kernels.lock().expect("kernels lock");
        let active = kernels
            .get(kernel_id)
            .ok_or_else(|| ServerError::NotFound {
                what: "kernel",
                id: kernel_id.to_string(),
            })?;
        let mut out = Vec::new();
        while let Ok(msg) = active.inbox_rx.try_recv() {
            out.push(msg);
        }
        Ok(out)
    }
}
