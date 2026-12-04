//! The [`ContentsService`] PORT (curate/manage): a MANAGED STORE of content —
//! cells, or references to cells owned by the registered [`SourceService`]s —
//! curated for one use case (e.g. keyed by JSONPath patterns). It acts as a
//! PROXY for fetch-by-reference: `retrieve(reference)` resolves the curated
//! reference and delegates the actual cell fetch to the source that owns it
//! (local file store, remote, in-memory — mixed freely). Plus its base error
//! enum [`ContentsError`].
//!
//! CRUD (`save`/`delete`/`list`) are OPTIONAL port methods — default bodies
//! return the standard `NotImplemented` adapter error — so a read-only
//! contents (pure proxy) stays valid; a managing contents (e.g. the
//! jsonpath-notebook path→reference store, the fn slug registry) overrides
//! them. The default runtime implements this port as the router over the
//! registered contents services, falling back to the source registry.

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use super::source::SourceError;

/// Errors from the [`ContentsService`] port.
#[non_exhaustive]
#[derive(Debug)]
pub enum ContentsError {
    /// The reference does not resolve to any content.
    NotFound(String),
    /// The reference scheme is not supported by this contents service.
    UnsupportedReference(String),
    /// The underlying source lookup failed (routed through).
    Source(SourceError),
    /// Adapter-defined failure (incl. the optional CRUD methods'
    /// `NotImplemented` default), boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for ContentsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentsError::NotFound(msg) => write!(f, "content not found: {msg}"),
            ContentsError::UnsupportedReference(msg) => write!(f, "unsupported reference: {msg}"),
            ContentsError::Source(err) => write!(f, "source: {err}"),
            ContentsError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for ContentsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ContentsError::Source(err) => Some(err),
            ContentsError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<SourceError> for ContentsError {
    fn from(err: SourceError) -> Self {
        ContentsError::Source(err)
    }
}

/// The standard "optional port method" error body.
fn not_implemented(op: &str) -> ContentsError {
    ContentsError::Adapter(Box::new(crate::domain::error::NotImplemented(
        op.to_string(),
    )))
}

/// A managed, curated store of content that proxies fetch-by-reference to the
/// sources. The default `ComposedNotebookRuntime` implements this port as the
/// router over the registered contents services (with fallback to sources).
#[async_trait(?Send)]
pub trait ContentsService {
    /// Stable identity slug of this contents service (routing/introspection).
    /// Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The contents service's descriptor entity (standard `DESC_*` keys: `id`,
    /// `kind: "contents"`, `schemes`). Default: id + kind only.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("contents".to_string()));
        descriptor
    }

    /// Retrieve the content (resolved cell) for `reference`: resolve the
    /// curated reference, then proxy the fetch to the owning source.
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError>;

    /// Save `content` under `reference` in this contents store. Default:
    /// `NotImplemented` (read-only contents).
    async fn save(
        &self,
        _reference: &EntityMap,
        _content: &EntityMap,
    ) -> Result<(), ContentsError> {
        Err(not_implemented("contents.save"))
    }

    /// Delete the content stored under `reference`. Default: `NotImplemented`.
    async fn delete(&self, _reference: &EntityMap) -> Result<(), ContentsError> {
        Err(not_implemented("contents.delete"))
    }

    /// List the stored references. Default: `NotImplemented`.
    async fn list(&self) -> Result<Vec<EntityMap>, ContentsError> {
        Err(not_implemented("contents.list"))
    }
}
