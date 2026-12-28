//! jupyter-server domain, server side: the REST/WS model shapes (ADR 0019).
//! These mirror the `/api/*` resources of a jupyter server; they are plain data,
//! serializable through the protocol crate's wire adapters later.

use dyn_rt_jupyter_protocol::domain::Notebook;
use dyn_rt_reflect::EntityMap;

/// Language metadata reported in `kernel_info_reply`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageInfo {
    pub name: String,
    pub version: String,
    pub mimetype: String,
    pub file_extension: String,
}

/// Static kernel metadata returned by `kernel_info_request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelInfo {
    pub protocol_version: String,
    pub implementation: String,
    pub language_info: LanguageInfo,
    pub banner: String,
}

/// A kernel spec entry (`GET /api/kernelspecs`): one available kernel kind.
#[derive(Debug, Clone)]
pub struct KernelSpec {
    pub name: String,
    pub display_name: String,
    pub language: String,
    /// Extension metadata (capabilities the kernel declares, e.g. directive ids).
    pub metadata: EntityMap,
}

/// A running kernel (`/api/kernels` entries).
#[derive(Debug, Clone)]
pub struct KernelModel {
    pub id: String,
    pub name: String,
    pub last_activity: String,
    pub execution_state: String,
    pub connections: usize,
}

/// A client session bound to a notebook path + kernel (`/api/sessions`).
#[derive(Debug, Clone)]
pub struct SessionModel {
    pub id: String,
    pub path: String,
    pub name: String,
    pub kernel: KernelModel,
}

/// `POST /api/sessions` body.
#[derive(Debug, Clone)]
pub struct CreateSessionRequest {
    pub path: String,
    pub kernel_name: Option<String>,
    /// Notebook-level metadata override (from the `.ipynb` when absent).
    pub notebook_metadata: Option<EntityMap>,
}

/// `PATCH /api/sessions/{id}` body.
#[derive(Debug, Clone, Default)]
pub struct PatchSessionRequest {
    pub path: Option<String>,
    pub name: Option<String>,
    pub kernel_name: Option<String>,
}

/// The stored content of a path: a notebook document, raw text, or a directory
/// listing. Notebooks are opaque `Notebook` trees (pure-JSON EntityMap).
#[derive(Debug, Clone)]
pub enum Content {
    Notebook(Notebook),
    Text(String),
    Directory(Vec<String>),
}

/// A contents model (`/api/contents/{path}`).
#[derive(Debug, Clone)]
pub struct ContentModel {
    pub path: String,
    pub content: Content,
    pub created: String,
    pub last_modified: String,
}

/// A checkpoint of a contents path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkpoint {
    pub id: String,
    pub last_modified: String,
}
