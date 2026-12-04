//! The [`SourceService`] PORT (find): resolves a reference (an opaque entity, e.g.
//! `{notebook, cell}`) into the resolved-cell entity. Plus its base error
//! enum [`SourceError`].

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

/// Errors from the [`SourceService`] port.
#[non_exhaustive]
#[derive(Debug)]
pub enum SourceError {
    /// The referenced notebook file is not a schema-valid nbformat v4 document.
    InvalidNotebook(String),
    /// The reference does not resolve to a notebook/cell.
    NotFound(String),
    /// The reference scheme is not supported by this source.
    UnsupportedReference(String),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::InvalidNotebook(msg) => write!(f, "invalid notebook: {msg}"),
            SourceError::NotFound(msg) => write!(f, "reference not found: {msg}"),
            SourceError::UnsupportedReference(msg) => write!(f, "unsupported reference: {msg}"),
            SourceError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for SourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SourceError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Finds and resolves the cell that needs to be executed, from any kind of
/// source (local files, remote URLs, in-memory) — each source declares
/// what its references mean.
#[async_trait(?Send)]
pub trait SourceService {
    /// Stable identity slug of this source (routing/introspection in
    /// polyglot compositions). Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The source's descriptor entity (standard `DESC_*` keys: `id`, `kind`,
    /// `schemes`) for introspection and polyglot scheme routing. Default: id
    /// + kind only, no schemes.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("source".to_string()));
        descriptor
    }

    /// Resolve `reference` (an opaque entity, e.g. `{notebook, cell}`) into
    /// the resolved-cell entity.
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError>;
}
