//! The GENERAL composed server hub (ADR 0018): transport-agnostic — it is not
//! in-memory-specific and not HTTP/WS/ZMQ-specific. `ComposedServer` implements
//! the server-hub ports ([`KernelManager`], [`SessionManager`], and
//! [`ContentsService`] by delegation) over three seams: a
//! [`KernelProvisioner`] (launches kernel backends), a [`ContentsService`]
//! (stores the notebook documents; `InMemoryContents` is the default), and a
//! list of [`ServerExtension`]s (e.g. the kernel-registry extension) that get
//! first refusal on vendor `dynrt.*` frames before anything reaches a kernel.
//!
//! A TRANSPORT adapter (WebSocket/REST in axum, MessagePort in a browser,
//! in-memory in tests) is a thin shell over `ComposedChannel`: it feeds
//! incoming frames to `send` and ships frames from `subscribe` to sockets.
//! The request pipeline per frame is: server locates the cell
//! (`content.cell_id` → `cell_by_id` in the stored document) → vendor
//! extension frames answered by the extensions → everything else to
//! `KernelBackend::handle_request` (busy/idle state machine included), with
//! every emitted frame broadcast to all subscribed channels of that kernel.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::application::extensions::{dispatch_extension, is_extension_request};
use crate::application::server::{cell_by_id, notebook_metadata};
use crate::domain::extensions::ServerExtension;
use crate::domain::kernel::{KernelBackend, KernelProvisioner, MessageSink};
use crate::domain::models::{
    Checkpoint, ContentModel, ContentType, CreateSessionRequest, ExecutionContext, ExecutionState,
    KernelModel, PatchSessionRequest, SessionModel,
};
use crate::domain::server::error::{ContentsError, KernelManagerError, SessionError};
use crate::domain::server::ports::{
    ChannelConnection, ContentsService, KernelManager, SessionManager,
};
use crate::domain::wire::{
    CELL_METADATA, CONTENT_CELL_ID, CONTENT_ENAME, CONTENT_EVALUE, CONTENT_STATUS, JupyterChannel,
    JupyterMessage, iso8601_now, reply,
};

type ListenerList = Rc<RefCell<Vec<Rc<dyn Fn(JupyterMessage)>>>>;
type MessageLog = Rc<RefCell<Vec<JupyterMessage>>>;

struct KernelEntry {
    model: KernelModel,
    backend: Rc<dyn KernelBackend>,
    listeners: ListenerList,
    log: MessageLog,
    /// The notebook path this kernel was started for (via a session) — used to
    /// locate `content.cell_id` cells in the stored document.
    notebook_path: RefCell<Option<String>>,
}

struct SessionEntry {
    model: SessionModel,
}

struct ServerInner {
    provisioner: Rc<dyn KernelProvisioner>,
    contents: Rc<dyn ContentsService>,
    extensions: RefCell<Vec<Rc<dyn ServerExtension>>>,
    kernels: RefCell<HashMap<String, Rc<KernelEntry>>>,
    kernel_order: RefCell<Vec<String>>,
    sessions: RefCell<HashMap<String, SessionEntry>>,
    session_order: RefCell<Vec<String>>,
    counter: Cell<u64>,
}

/// Broadcast sink: every frame the kernel (or an extension) emits is logged
/// and pushed to all subscribed channels of that kernel — the iopub fan-out.
struct BroadcastSink {
    log: MessageLog,
    listeners: ListenerList,
}

impl MessageSink for BroadcastSink {
    fn emit(&self, msg: JupyterMessage) {
        self.log.borrow_mut().push(msg.clone());
        for listener in self.listeners.borrow().iter() {
            listener(msg.clone());
        }
    }
}

/// The general composed server: provisioner + contents + extensions, wiring the
/// full client↔server↔kernel pipeline. Clone-cheap (shares one hub).
pub struct ComposedServer {
    inner: Rc<ServerInner>,
}

impl ComposedServer {
    pub fn new(provisioner: Rc<dyn KernelProvisioner>, contents: Rc<dyn ContentsService>) -> Self {
        ComposedServer {
            inner: Rc::new(ServerInner {
                provisioner,
                contents,
                extensions: RefCell::new(Vec::new()),
                kernels: RefCell::new(HashMap::new()),
                kernel_order: RefCell::new(Vec::new()),
                sessions: RefCell::new(HashMap::new()),
                session_order: RefCell::new(Vec::new()),
                counter: Cell::new(0),
            }),
        }
    }

    /// Builder: accept a vendor extension (e.g. the kernel registry).
    pub fn with_extension(self, extension: Rc<dyn ServerExtension>) -> Self {
        self.add_extension(extension);
        self
    }

    /// Accept a vendor extension at runtime.
    pub fn add_extension(&self, extension: Rc<dyn ServerExtension>) {
        self.inner.extensions.borrow_mut().push(extension);
    }

    pub fn provisioner(&self) -> Rc<dyn KernelProvisioner> {
        self.inner.provisioner.clone()
    }

    /// Open a channel to a running kernel as the CONCRETE type (in-program /
    /// test transports keep the handle for `log()`); the port method
    /// `connect_channels` boxes the same value.
    pub fn open_channel(&self, kernel_id: &str) -> Result<ComposedChannel, KernelManagerError> {
        let entry = self
            .inner
            .kernels
            .borrow()
            .get(kernel_id)
            .cloned()
            .ok_or_else(|| KernelManagerError::NotFound(kernel_id.to_string()))?;
        Ok(ComposedChannel {
            inner: self.inner.clone(),
            kernel_id: kernel_id.to_string(),
            entry,
            closed: Rc::new(Cell::new(false)),
        })
    }

    fn next_id(&self, prefix: &str) -> String {
        let n = self.inner.counter.get() + 1;
        self.inner.counter.set(n);
        format!("{prefix}-{n}")
    }
}

#[async_trait(?Send)]
impl KernelManager for ComposedServer {
    async fn start_kernel(
        &self,
        name: &str,
        notebook_metadata: Option<EntityMap>,
    ) -> Result<KernelModel, KernelManagerError> {
        let backend = self
            .inner
            .provisioner
            .launch(name, notebook_metadata)
            .await
            .map_err(|e| KernelManagerError::Adapter(Box::new(e)))?;
        let id = self.next_id("kernel");
        let model = KernelModel {
            id: id.clone(),
            name: name.to_string(),
            execution_state: ExecutionState::Idle,
            last_activity: iso8601_now(),
            connections: 0,
        };
        let entry = Rc::new(KernelEntry {
            model: model.clone(),
            backend: Rc::from(backend),
            listeners: Rc::new(RefCell::new(Vec::new())),
            log: Rc::new(RefCell::new(Vec::new())),
            notebook_path: RefCell::new(None),
        });
        self.inner.kernels.borrow_mut().insert(id.clone(), entry);
        self.inner.kernel_order.borrow_mut().push(id);
        Ok(model)
    }

    async fn get_kernel(&self, id: &str) -> Result<KernelModel, KernelManagerError> {
        self.inner
            .kernels
            .borrow()
            .get(id)
            .map(|entry| entry.model.clone())
            .ok_or_else(|| KernelManagerError::NotFound(id.to_string()))
    }

    async fn list_kernels(&self) -> Result<Vec<KernelModel>, KernelManagerError> {
        let order = self.inner.kernel_order.borrow();
        let kernels = self.inner.kernels.borrow();
        Ok(order
            .iter()
            .filter_map(|id| kernels.get(id).map(|entry| entry.model.clone()))
            .collect())
    }

    async fn interrupt_kernel(&self, id: &str) -> Result<(), KernelManagerError> {
        let entry = self
            .inner
            .kernels
            .borrow()
            .get(id)
            .cloned()
            .ok_or_else(|| KernelManagerError::NotFound(id.to_string()))?;
        entry
            .backend
            .interrupt()
            .await
            .map_err(|e| KernelManagerError::Adapter(Box::new(e)))
    }

    async fn restart_kernel(&self, id: &str) -> Result<(), KernelManagerError> {
        let entry = self
            .inner
            .kernels
            .borrow()
            .get(id)
            .cloned()
            .ok_or_else(|| KernelManagerError::NotFound(id.to_string()))?;
        entry
            .backend
            .shutdown(true)
            .await
            .map_err(|e| KernelManagerError::Adapter(Box::new(e)))
    }

    async fn shutdown_kernel(&self, id: &str) -> Result<(), KernelManagerError> {
        let entry = self
            .inner
            .kernels
            .borrow()
            .get(id)
            .cloned()
            .ok_or_else(|| KernelManagerError::NotFound(id.to_string()))?;
        entry
            .backend
            .shutdown(false)
            .await
            .map_err(|e| KernelManagerError::Adapter(Box::new(e)))?;
        self.inner.kernels.borrow_mut().remove(id);
        self.inner.kernel_order.borrow_mut().retain(|k| k != id);
        Ok(())
    }

    async fn connect_channels(
        &self,
        id: &str,
    ) -> Result<Box<dyn ChannelConnection>, KernelManagerError> {
        Ok(Box::new(self.open_channel(id)?))
    }
}

#[async_trait(?Send)]
impl SessionManager for ComposedServer {
    async fn create_or_get_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionModel, SessionError> {
        // an existing session for the same path + kernel is returned as-is
        {
            let sessions = self.inner.sessions.borrow();
            let order = self.inner.session_order.borrow();
            for id in order.iter() {
                if let Some(entry) = sessions.get(id) {
                    if entry.model.path == req.path && entry.model.kernel.name == req.kernel.name {
                        return Ok(entry.model.clone());
                    }
                }
            }
        }
        // metadata propagation: fetch the notebook, hand its metadata to launch
        let metadata = notebook_metadata(self.inner.contents.as_ref(), &req.path).await?;
        let kernel = self
            .start_kernel(&req.kernel.name, Some(metadata))
            .await
            .map_err(|e| SessionError::Adapter(Box::new(e)))?;
        // bind the notebook path to the kernel entry for cell_id location
        if let Some(entry) = self.inner.kernels.borrow().get(&kernel.id).cloned() {
            *entry.notebook_path.borrow_mut() = Some(req.path.clone());
        }
        let id = self.next_id("session");
        let model = SessionModel {
            id: id.clone(),
            path: req.path.clone(),
            name: req.name.clone().unwrap_or_else(|| req.path.clone()),
            session_type: req
                .session_type
                .clone()
                .unwrap_or_else(|| "notebook".to_string()),
            kernel,
        };
        self.inner.sessions.borrow_mut().insert(
            id.clone(),
            SessionEntry {
                model: model.clone(),
            },
        );
        self.inner.session_order.borrow_mut().push(id);
        Ok(model)
    }

    async fn get_session(&self, id: &str) -> Result<SessionModel, SessionError> {
        self.inner
            .sessions
            .borrow()
            .get(id)
            .map(|entry| entry.model.clone())
            .ok_or_else(|| SessionError::NotFound(id.to_string()))
    }

    async fn list_sessions(&self) -> Result<Vec<SessionModel>, SessionError> {
        let order = self.inner.session_order.borrow();
        let sessions = self.inner.sessions.borrow();
        Ok(order
            .iter()
            .filter_map(|id| sessions.get(id).map(|entry| entry.model.clone()))
            .collect())
    }

    async fn update_session(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, SessionError> {
        let mut sessions = self.inner.sessions.borrow_mut();
        let entry = sessions
            .get_mut(id)
            .ok_or_else(|| SessionError::NotFound(id.to_string()))?;
        if let Some(path) = patch.path {
            entry.model.path = path;
        }
        if let Some(kernel) = patch.kernel {
            if kernel.name != entry.model.kernel.name {
                return Err(SessionError::Adapter(Box::new(
                    KernelManagerError::Adapter(Box::new(SessionError::NotFound(
                        "kernel switch not supported by the in-memory hub".to_string(),
                    ))),
                )));
            }
        }
        Ok(entry.model.clone())
    }

    async fn delete_session(&self, id: &str) -> Result<(), SessionError> {
        if self.inner.sessions.borrow_mut().remove(id).is_none() {
            return Err(SessionError::NotFound(id.to_string()));
        }
        self.inner.session_order.borrow_mut().retain(|s| s != id);
        Ok(())
    }
}

/// The server's view of the contents port: pure delegation to the configured
/// `ContentsService`, so transports expose `/api/contents` unchanged.
#[async_trait(?Send)]
impl ContentsService for ComposedServer {
    async fn get(
        &self,
        path: &str,
        content: bool,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError> {
        self.inner.contents.get(path, content, file_type).await
    }

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ContentsError> {
        self.inner.contents.save(path, model).await
    }

    async fn create_untitled(
        &self,
        directory_path: &str,
        ext: Option<&str>,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError> {
        self.inner
            .contents
            .create_untitled(directory_path, ext, file_type)
            .await
    }

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ContentsError> {
        self.inner.contents.rename(old_path, new_path).await
    }

    async fn delete(&self, path: &str) -> Result<(), ContentsError> {
        self.inner.contents.delete(path).await
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ContentsError> {
        self.inner.contents.create_checkpoint(path).await
    }

    async fn restore_checkpoint(
        &self,
        path: &str,
        checkpoint_id: &str,
    ) -> Result<(), ContentsError> {
        self.inner
            .contents
            .restore_checkpoint(path, checkpoint_id)
            .await
    }
}

/// One client's connection into the hub — the transport-agnostic channel. A
/// WS adapter calls `send` per incoming frame and ships `subscribe`d frames to
/// the socket; in-memory transports call it directly.
pub struct ComposedChannel {
    inner: Rc<ServerInner>,
    kernel_id: String,
    entry: Rc<KernelEntry>,
    closed: Rc<Cell<bool>>,
}

impl ComposedChannel {
    /// Every frame emitted on this kernel so far (shared kernel log).
    pub fn log(&self) -> MessageLog {
        self.entry.log.clone()
    }
}

#[async_trait(?Send)]
impl ChannelConnection for ComposedChannel {
    async fn send(
        &self,
        msg: JupyterMessage,
        ctx: &ExecutionContext,
    ) -> Result<(), KernelManagerError> {
        if self.closed.get() {
            return Err(KernelManagerError::Closed(format!(
                "channel to kernel {} closed",
                self.kernel_id
            )));
        }
        // the server locates the cell: content.cell_id → cell_by_id in the
        // stored notebook document bound to this kernel
        let mut ctx = ctx.clone();
        if ctx.cell_metadata.is_none() {
            if let Some(cell_id) = msg.content.get_str(CONTENT_CELL_ID) {
                let path = self.entry.notebook_path.borrow().clone();
                if let Some(path) = path {
                    if let Ok(model) = self
                        .inner
                        .contents
                        .get(&path, true, Some(ContentType::Notebook))
                        .await
                    {
                        if let Some(doc) = model.content {
                            if let Some(doc) = doc.reflect_as_any().downcast_ref::<EntityMap>() {
                                if let Some(cell) = cell_by_id(doc, cell_id) {
                                    ctx.cell_metadata = Some(
                                        cell.get(CELL_METADATA)
                                            .and_then(|m| {
                                                m.reflect_as_any().downcast_ref::<EntityMap>()
                                            })
                                            .cloned()
                                            .unwrap_or_default(),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        let sink = BroadcastSink {
            log: self.entry.log.clone(),
            listeners: self.entry.listeners.clone(),
        };
        if is_extension_request(&msg.header.msg_type) {
            // vendor extension frames are answered by the extensions, never
            // forwarded to the kernel
            let extensions = self.inner.extensions.borrow().clone();
            match dispatch_extension(&extensions, &msg, &ctx).await {
                Ok(Some(reply_msg)) => {
                    sink.emit(reply_msg);
                    Ok(())
                }
                Ok(None) => {
                    let mut content = EntityMap::new();
                    content.insert(CONTENT_STATUS, box_reflect("error".to_string()));
                    content.insert(
                        CONTENT_ENAME,
                        box_reflect("UnsupportedExtension".to_string()),
                    );
                    content.insert(
                        CONTENT_EVALUE,
                        box_reflect(format!("no extension handles {}", msg.header.msg_type)),
                    );
                    let reply_type = msg.header.msg_type.replace("request", "reply");
                    sink.emit(reply(&msg, JupyterChannel::Shell, &reply_type, content));
                    Ok(())
                }
                Err(e) => Err(KernelManagerError::Adapter(Box::new(e))),
            }
        } else {
            self.entry
                .backend
                .handle_request(msg, &ctx, &sink)
                .await
                .map_err(|e| KernelManagerError::Adapter(Box::new(e)))
        }
    }

    fn subscribe(&self, listener: Rc<dyn Fn(JupyterMessage)>) -> Rc<dyn Fn()> {
        let id = listener.clone();
        self.entry.listeners.borrow_mut().push(listener);
        let listeners = self.entry.listeners.clone();
        Rc::new(move || {
            listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, &id));
        })
    }

    fn close(&self) {
        self.closed.set(true);
    }
}

/// The default in-memory `ContentsService`: a path → document map with
/// checkpoints. A real server adapter backs this with the filesystem or S3.
pub struct InMemoryContents {
    entries: RefCell<HashMap<String, ContentModel>>,
    checkpoints: RefCell<HashMap<String, Vec<Checkpoint>>>,
    counter: Cell<u64>,
}

impl Default for InMemoryContents {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryContents {
    pub fn new() -> Self {
        InMemoryContents {
            entries: RefCell::new(HashMap::new()),
            checkpoints: RefCell::new(HashMap::new()),
            counter: Cell::new(0),
        }
    }

    /// Store a document (e.g. a parsed `.ipynb` entity) at `path`.
    pub fn put(&self, path: &str, content: Box<dyn Reflect>) {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let model = ContentModel {
            path: path.to_string(),
            name,
            content_type: ContentType::Notebook,
            content: Some(content),
            format: Some("json".to_string()),
            mimetype: Some("application/x-ipynb+json".to_string()),
            last_modified: iso8601_now(),
        };
        self.entries.borrow_mut().insert(path.to_string(), model);
    }
}

#[async_trait(?Send)]
impl ContentsService for InMemoryContents {
    async fn get(
        &self,
        path: &str,
        content: bool,
        _file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError> {
        let entries = self.entries.borrow();
        let model = entries
            .get(path)
            .ok_or_else(|| ContentsError::NotFound(path.to_string()))?;
        let mut model = model.clone();
        if !content {
            model.content = None;
        }
        Ok(model)
    }

    async fn save(&self, path: &str, model: ContentModel) -> Result<ContentModel, ContentsError> {
        if !self.entries.borrow().contains_key(path) {
            return Err(ContentsError::NotFound(path.to_string()));
        }
        let mut model = model;
        model.path = path.to_string();
        model.last_modified = iso8601_now();
        self.entries
            .borrow_mut()
            .insert(path.to_string(), model.clone());
        Ok(model)
    }

    async fn create_untitled(
        &self,
        directory_path: &str,
        ext: Option<&str>,
        file_type: Option<ContentType>,
    ) -> Result<ContentModel, ContentsError> {
        let n = self.counter.get() + 1;
        self.counter.set(n);
        let ext = ext.unwrap_or("ipynb");
        let file_type = file_type.unwrap_or(ContentType::Notebook);
        let name = format!("untitled-{n}.{ext}");
        let path = if directory_path.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", directory_path.trim_end_matches('/'))
        };
        let model = ContentModel {
            path: path.clone(),
            name,
            content_type: file_type,
            content: None,
            format: None,
            mimetype: None,
            last_modified: iso8601_now(),
        };
        self.entries
            .borrow_mut()
            .insert(path.clone(), model.clone());
        Ok(model)
    }

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ContentsError> {
        let mut entries = self.entries.borrow_mut();
        let mut model = entries
            .remove(old_path)
            .ok_or_else(|| ContentsError::NotFound(old_path.to_string()))?;
        model.path = new_path.to_string();
        model.name = new_path.rsplit('/').next().unwrap_or(new_path).to_string();
        model.last_modified = iso8601_now();
        entries.insert(new_path.to_string(), model.clone());
        Ok(model)
    }

    async fn delete(&self, path: &str) -> Result<(), ContentsError> {
        if self.entries.borrow_mut().remove(path).is_none() {
            return Err(ContentsError::NotFound(path.to_string()));
        }
        Ok(())
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ContentsError> {
        if !self.entries.borrow().contains_key(path) {
            return Err(ContentsError::NotFound(path.to_string()));
        }
        let n = self.counter.get() + 1;
        self.counter.set(n);
        let checkpoint = Checkpoint {
            id: format!("ckpt-{n}"),
            last_modified: iso8601_now(),
        };
        self.checkpoints
            .borrow_mut()
            .entry(path.to_string())
            .or_default()
            .push(checkpoint.clone());
        Ok(checkpoint)
    }

    async fn restore_checkpoint(
        &self,
        path: &str,
        checkpoint_id: &str,
    ) -> Result<(), ContentsError> {
        let checkpoints = self.checkpoints.borrow();
        let found = checkpoints
            .get(path)
            .is_some_and(|list| list.iter().any(|c| c.id == checkpoint_id));
        if !found {
            return Err(ContentsError::CheckpointNotFound(checkpoint_id.to_string()));
        }
        Ok(())
    }
}
