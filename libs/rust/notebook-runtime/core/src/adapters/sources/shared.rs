//! `SharedSource`: a `SourceService` adapter that delegates every port method to a
//! shared `Rc<dyn SourceService>`. It lets ONE source instance be registered into
//! several runtimes/registries at once without cloning it (mirror of
//! `adapters::runtimes::SharedDispatcher` for kernels) — e.g. one `FnSource`
//! (owning the shared fn registry) serving several path-notebook registries.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::domain::{SourceError, SourceService};

/// A `SourceService` that forwards to a shared inner source.
pub struct SharedSource {
    inner: Rc<dyn SourceService>,
}

impl SharedSource {
    pub fn new(inner: Rc<dyn SourceService>) -> Self {
        SharedSource { inner }
    }

    /// The shared inner source.
    pub fn inner(&self) -> &Rc<dyn SourceService> {
        &self.inner
    }
}

#[async_trait(?Send)]
impl SourceService for SharedSource {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn descriptor(&self) -> EntityMap {
        self.inner.descriptor()
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        self.inner.retrieve(reference).await
    }
}
