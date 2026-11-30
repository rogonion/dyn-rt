//! Server-side models (ADR 0017): kernel info/specs, kernel/session models,
//! contents models, and the per-request [`ExecutionContext`]. All plain domain
//! structs over `EntityMap`/`String` — no transport or JSON dependency.

use dyn_rt_reflect::{EntityMap, Reflect};

/// Language metadata returned in `kernel_info_reply` (frontend uses it for
/// syntax highlighting, file extensions, banners).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageInfo {
    pub name: String,
    pub version: String,
    pub mimetype: String,
    pub file_extension: String,
}

/// Static metadata a [`KernelBackend`](super::ports::KernelBackend) returns for
/// `kernel_info_request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelInfo {
    pub protocol_version: String,
    pub implementation: String,
    pub implementation_version: String,
    pub language_info: LanguageInfo,
    pub banner: String,
}

/// A kernelspec entry served by `KernelProvisioner::list_specs` (the
/// `/api/kernelspecs` payload): how a frontend displays and launches a kernel.
#[derive(Debug, Clone)]
pub struct KernelSpec {
    /// Internal kernel id (e.g. `dynrt-fn`).
    pub name: String,
    pub display_name: String,
    pub language: String,
    /// Custom metadata capabilities (e.g. the `dynrt` extension version).
    pub metadata: EntityMap,
}

/// Lifecycle state of a running kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionState {
    Starting,
    Idle,
    Busy,
    Restarting,
}

impl ExecutionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionState::Starting => "starting",
            ExecutionState::Idle => "idle",
            ExecutionState::Busy => "busy",
            ExecutionState::Restarting => "restarting",
        }
    }
}

/// A running kernel record (`/api/kernels` payload).
#[derive(Debug, Clone)]
pub struct KernelModel {
    pub id: String,
    pub name: String,
    pub execution_state: ExecutionState,
    /// ISO 8601 timestamp of last activity.
    pub last_activity: String,
    pub connections: u64,
}

/// The kind of a contents entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    Notebook,
    File,
    Directory,
}

impl ContentType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ContentType::Notebook => "notebook",
            ContentType::File => "file",
            ContentType::Directory => "directory",
        }
    }
}

/// A contents entry (`/api/contents` payload). `content` is the reflected
/// document (for notebooks the nbformat document entity) when requested.
pub struct ContentModel {
    pub path: String,
    pub name: String,
    pub content_type: ContentType,
    pub content: Option<Box<dyn Reflect>>,
    /// `json`/`text`/`base64` — the wire format of `content`.
    pub format: Option<String>,
    pub mimetype: Option<String>,
    /// ISO 8601 timestamp.
    pub last_modified: String,
}

impl Clone for ContentModel {
    fn clone(&self) -> Self {
        ContentModel {
            path: self.path.clone(),
            name: self.name.clone(),
            content_type: self.content_type,
            content: self.content.as_ref().map(|c| c.reflect_clone()),
            format: self.format.clone(),
            mimetype: self.mimetype.clone(),
            last_modified: self.last_modified.clone(),
        }
    }
}

impl std::fmt::Debug for ContentModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContentModel")
            .field("path", &self.path)
            .field("name", &self.name)
            .field("content_type", &self.content_type)
            .field(
                "content",
                &self
                    .content
                    .as_ref()
                    .map(|c| c.reflect_stable_string())
                    .unwrap_or_else(|| "None".to_string()),
            )
            .field("format", &self.format)
            .field("mimetype", &self.mimetype)
            .field("last_modified", &self.last_modified)
            .finish()
    }
}

/// An immutable snapshot descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub id: String,
    pub last_modified: String,
}

/// The kernel selection inside a session request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelSelection {
    pub name: String,
}

/// `POST /api/sessions` payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSessionRequest {
    pub path: String,
    pub name: Option<String>,
    /// Usually `"notebook"`.
    pub session_type: Option<String>,
    pub kernel: KernelSelection,
}

/// `PATCH /api/sessions/{id}` payload.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchSessionRequest {
    pub path: Option<String>,
    pub kernel: Option<KernelSelection>,
}

/// A session record: binds a document path to a running kernel so multiple
/// views of one notebook share kernel state.
#[derive(Debug, Clone)]
pub struct SessionModel {
    pub id: String,
    pub path: String,
    pub name: String,
    pub session_type: String,
    pub kernel: KernelModel,
}

/// Per-request execution context: the session plus the custom metadata
/// extracted from the notebook document and the executed cell — this is what
/// the backend inspects to configure host bindings (e.g. `metadata.dynrt.expose`
/// resolved against its fn registry).
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    pub session_id: String,
    /// Top-level `metadata` of the `.ipynb` document.
    pub notebook_metadata: EntityMap,
    /// The executed cell's `metadata`, when the request carries one.
    pub cell_metadata: Option<EntityMap>,
}
