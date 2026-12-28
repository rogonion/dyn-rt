//! Default in-process SessionManager (ADR 0019): binds a notebook path to a
//! running kernel. Creating a session fetches the notebook via the contents
//! service, extracts its metadata (kernelspec name wins), and starts the
//! kernel through the kernel manager.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use dyn_rt_jupyter_protocol::application::new_msg_id;
use dyn_rt_reflect::EntityMap;

use crate::domain::server::{
    ContentsService, CreateSessionRequest, KernelManager, PatchSessionRequest, SessionManager,
    SessionModel,
};
use crate::error::ServerError;

/// Default kernel name used when the notebook metadata has no kernelspec.
pub const DEFAULT_KERNEL_NAME: &str = "dynrt";

/// Session manager over any contents service + kernel manager.
pub struct DefaultSessionManager<C: ContentsService, K: KernelManager> {
    contents: C,
    kernels: K,
    sessions: Mutex<HashMap<String, SessionModel>>,
    by_path: Mutex<HashMap<String, String>>,
}

impl<C: ContentsService, K: KernelManager> DefaultSessionManager<C, K> {
    pub fn new(contents: C, kernels: K) -> Self {
        DefaultSessionManager {
            contents,
            kernels,
            sessions: Mutex::new(HashMap::new()),
            by_path: Mutex::new(HashMap::new()),
        }
    }

    /// The kernel name for a session request: explicit request arg, else the
    /// notebook's kernelspec metadata, else the default.
    fn resolve_kernel_name(
        req: &CreateSessionRequest,
        notebook_metadata: Option<&EntityMap>,
    ) -> String {
        if let Some(name) = &req.kernel_name {
            return name.clone();
        }
        if let Some(meta) = notebook_metadata {
            if let Some(name) = meta
                .get("kernelspec")
                .and_then(|k| k.reflect_as_any().downcast_ref::<EntityMap>())
                .and_then(|k| k.get_str("name"))
            {
                return name.to_string();
            }
        }
        DEFAULT_KERNEL_NAME.to_string()
    }
}

#[async_trait(?Send)]
impl<C: ContentsService, K: KernelManager> SessionManager for DefaultSessionManager<C, K> {
    async fn create_or_get(&self, req: CreateSessionRequest) -> Result<SessionModel, ServerError> {
        {
            let by_path = self.by_path.lock().expect("by_path lock");
            if let Some(id) = by_path.get(&req.path) {
                let sessions = self.sessions.lock().expect("sessions lock");
                if let Some(session) = sessions.get(id) {
                    return Ok(session.clone());
                }
            }
        }
        // fetch the notebook and extract its metadata (protocol fidelity only;
        // the dyn-rt core never requires it — ADR 0018)
        let model = self.contents.get(&req.path, true).await?;
        let notebook_metadata = match &model.content {
            crate::domain::server::Content::Notebook(notebook) => notebook.metadata().cloned(),
            _ => None,
        };
        let metadata = req.notebook_metadata.clone().or(notebook_metadata);
        let kernel_name = Self::resolve_kernel_name(&req, metadata.as_ref());
        let kernel = self.kernels.start_kernel(&kernel_name, metadata).await?;
        let name = req.path.rsplit('/').next().unwrap_or(&req.path).to_string();
        let session = SessionModel {
            id: new_msg_id(),
            path: req.path.clone(),
            name,
            kernel,
        };
        let mut sessions = self.sessions.lock().expect("sessions lock");
        let mut by_path = self.by_path.lock().expect("by_path lock");
        by_path.insert(req.path.clone(), session.id.clone());
        sessions.insert(session.id.clone(), session.clone());
        Ok(session)
    }

    async fn get(&self, id: &str) -> Result<SessionModel, ServerError> {
        self.sessions
            .lock()
            .expect("sessions lock")
            .get(id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound {
                what: "session",
                id: id.to_string(),
            })
    }

    async fn list(&self) -> Result<Vec<SessionModel>, ServerError> {
        Ok(self
            .sessions
            .lock()
            .expect("sessions lock")
            .values()
            .cloned()
            .collect())
    }

    async fn update(
        &self,
        id: &str,
        patch: PatchSessionRequest,
    ) -> Result<SessionModel, ServerError> {
        let mut sessions = self.sessions.lock().expect("sessions lock");
        let session = sessions.get_mut(id).ok_or_else(|| ServerError::NotFound {
            what: "session",
            id: id.to_string(),
        })?;
        if let Some(path) = patch.path {
            let mut by_path = self.by_path.lock().expect("by_path lock");
            by_path.remove(&session.path);
            by_path.insert(path.clone(), id.to_string());
            session.path = path;
        }
        if let Some(name) = patch.name {
            session.name = name;
        }
        if let Some(kernel_name) = patch.kernel_name {
            self.kernels.shutdown_kernel(&session.kernel.id).await?;
            session.kernel = self.kernels.start_kernel(&kernel_name, None).await?;
        }
        Ok(session.clone())
    }

    async fn delete(&self, id: &str) -> Result<(), ServerError> {
        let mut sessions = self.sessions.lock().expect("sessions lock");
        let session = sessions.remove(id).ok_or_else(|| ServerError::NotFound {
            what: "session",
            id: id.to_string(),
        })?;
        self.by_path
            .lock()
            .expect("by_path lock")
            .remove(&session.path);
        self.kernels.shutdown_kernel(&session.kernel.id).await?;
        Ok(())
    }
}
