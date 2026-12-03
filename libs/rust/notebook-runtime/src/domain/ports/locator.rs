//! The [`Locator`] PORT (find): resolves a reference (an opaque entity, e.g.
//! `{notebook, cell}`) into the resolved-cell entity. Plus its base error
//! enum [`LocatorError`].

use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

/// Errors from the [`Locator`] port.
#[non_exhaustive]
#[derive(Debug)]
pub enum LocatorError {
    /// The referenced notebook file is not a schema-valid nbformat v4 document.
    InvalidNotebook(String),
    /// The reference does not resolve to a notebook/cell.
    NotFound(String),
    /// The reference scheme is not supported by this locator.
    UnsupportedReference(String),
    /// Adapter-defined failure, boxed; downcast via `Error::source()`.
    Adapter(Box<dyn std::error::Error>),
}

impl fmt::Display for LocatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocatorError::InvalidNotebook(msg) => write!(f, "invalid notebook: {msg}"),
            LocatorError::NotFound(msg) => write!(f, "reference not found: {msg}"),
            LocatorError::UnsupportedReference(msg) => write!(f, "unsupported reference: {msg}"),
            LocatorError::Adapter(err) => write!(f, "adapter error: {err}"),
        }
    }
}

impl std::error::Error for LocatorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LocatorError::Adapter(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

/// Finds and resolves the cell that needs to be executed, from any kind of
/// source (local files, remote URLs, in-memory) — each locator declares
/// what its references mean.
#[async_trait(?Send)]
pub trait Locator {
    /// Stable identity slug of this locator (routing/introspection in
    /// polyglot compositions). Default: the type name.
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// The locator's descriptor entity (standard `DESC_*` keys: `id`, `kind`,
    /// `schemes`) for introspection and polyglot scheme routing. Default: id
    /// + kind only, no schemes.
    fn descriptor(&self) -> EntityMap {
        let mut descriptor = EntityMap::new();
        descriptor.insert("id", box_reflect(self.id().to_string()));
        descriptor.insert("kind", box_reflect("locator".to_string()));
        descriptor
    }

    /// Resolve `reference` (an opaque entity, e.g. `{notebook, cell}`) into
    /// the resolved-cell entity.
    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError>;
}
