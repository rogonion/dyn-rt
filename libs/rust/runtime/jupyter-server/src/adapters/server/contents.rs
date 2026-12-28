//! Default in-process ContentsService (ADR 0019): an in-memory store of
//! notebook/file content. It stores and passes notebook documents opaquely;
//! it never interprets cells (ADR 0018).
//!
//! The store is not `Send`/`Sync` (reflected values are `Box<dyn Reflect>`,
//! not `Send`) — fine for the single-threaded in-process server.
#![allow(clippy::arc_with_non_send_sync)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dyn_rt_jupyter_protocol::application::{new_msg_id, system_date_iso8601};
use dyn_rt_jupyter_protocol::domain::{JsonSeq, Notebook, nb};
use dyn_rt_reflect::entity_map;

use async_trait::async_trait;

use crate::domain::server::{Checkpoint, Content, ContentModel, ContentsService};
use crate::error::ServerError;

/// Checkpoint snapshots of one path.
type CheckpointList = Vec<(Checkpoint, ContentModel)>;

/// In-memory contents service: paths -> content models, plus checkpoint
/// snapshots per path. `Clone` shares the same store (Arc inside), so the
/// composed server and its session manager see the same files.
#[derive(Clone)]
pub struct InMemoryContentsService {
    files: Arc<Mutex<HashMap<String, ContentModel>>>,
    checkpoints: Arc<Mutex<HashMap<String, CheckpointList>>>,
}

impl Default for InMemoryContentsService {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryContentsService {
    pub fn new() -> Self {
        InMemoryContentsService {
            files: Arc::new(Mutex::new(HashMap::new())),
            checkpoints: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn not_found(path: &str) -> ServerError {
        ServerError::NotFound {
            what: "contents path",
            id: path.to_string(),
        }
    }

    fn now() -> String {
        system_date_iso8601()
    }
}

/// Builds an empty nbformat v4 notebook document.
pub fn empty_notebook() -> Notebook {
    Notebook::from_map(entity_map! {
        nb::CELLS => JsonSeq::new(),
        nb::METADATA => dyn_rt_reflect::EntityMap::new(),
        nb::NBFORMAT => 4i64,
        nb::NBFORMAT_MINOR => 5i64,
    })
}

#[async_trait(?Send)]
impl ContentsService for InMemoryContentsService {
    async fn get(&self, path: &str, content: bool) -> Result<ContentModel, ServerError> {
        let files = self.files.lock().expect("contents lock");
        let model = files.get(path).ok_or_else(|| Self::not_found(path))?;
        if content {
            Ok(model.clone())
        } else {
            let mut shallow = model.clone();
            shallow.content = match &model.content {
                Content::Notebook(_) => Content::Notebook(empty_notebook()),
                Content::Text(_) => Content::Text(String::new()),
                Content::Directory(entries) => Content::Directory(entries.clone()),
            };
            Ok(shallow)
        }
    }

    async fn save(&self, path: &str, mut model: ContentModel) -> Result<ContentModel, ServerError> {
        model.path = path.to_string();
        model.last_modified = Self::now();
        if model.created.is_empty() {
            model.created = model.last_modified.clone();
        }
        let mut files = self.files.lock().expect("contents lock");
        files.insert(path.to_string(), model.clone());
        Ok(model)
    }

    async fn create_untitled(
        &self,
        path: &str,
        ext: Option<&str>,
        file_type: Option<&str>,
    ) -> Result<ContentModel, ServerError> {
        let name = match ext {
            Some("ipynb") => "untitled.ipynb".to_string(),
            Some(other) => format!("untitled.{other}"),
            None => "untitled".to_string(),
        };
        let full_path = if path.is_empty() || path.ends_with('/') {
            format!("{path}{name}")
        } else {
            format!("{path}/{name}")
        };
        let content = match file_type {
            Some("notebook") | Some("ipynb") => Content::Notebook(empty_notebook()),
            Some("directory") => Content::Directory(Vec::new()),
            _ => Content::Text(String::new()),
        };
        let model = ContentModel {
            path: full_path.clone(),
            content,
            created: Self::now(),
            last_modified: Self::now(),
        };
        self.save(&full_path, model).await
    }

    async fn rename(&self, old_path: &str, new_path: &str) -> Result<ContentModel, ServerError> {
        let mut files = self.files.lock().expect("contents lock");
        let mut model = files
            .remove(old_path)
            .ok_or_else(|| Self::not_found(old_path))?;
        model.path = new_path.to_string();
        model.last_modified = Self::now();
        files.insert(new_path.to_string(), model.clone());
        Ok(model)
    }

    async fn delete(&self, path: &str) -> Result<(), ServerError> {
        let mut files = self.files.lock().expect("contents lock");
        files.remove(path).ok_or_else(|| Self::not_found(path))?;
        Ok(())
    }

    async fn create_checkpoint(&self, path: &str) -> Result<Checkpoint, ServerError> {
        let files = self.files.lock().expect("contents lock");
        let model = files
            .get(path)
            .ok_or_else(|| Self::not_found(path))?
            .clone();
        drop(files);
        let checkpoint = Checkpoint {
            id: new_msg_id(),
            last_modified: Self::now(),
        };
        self.checkpoints
            .lock()
            .expect("checkpoints lock")
            .entry(path.to_string())
            .or_default()
            .push((checkpoint.clone(), model));
        Ok(checkpoint)
    }

    async fn restore_checkpoint(&self, path: &str, checkpoint_id: &str) -> Result<(), ServerError> {
        let model = {
            let checkpoints = self.checkpoints.lock().expect("checkpoints lock");
            let list = checkpoints.get(path).ok_or_else(|| Self::not_found(path))?;
            list.iter()
                .find(|(cp, _)| cp.id == checkpoint_id)
                .map(|(_, model)| model.clone())
                .ok_or_else(|| ServerError::NotFound {
                    what: "checkpoint",
                    id: checkpoint_id.to_string(),
                })?
        };
        let mut files = self.files.lock().expect("contents lock");
        files.insert(path.to_string(), model);
        Ok(())
    }
}
