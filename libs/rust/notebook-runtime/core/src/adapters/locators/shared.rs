//! `SharedLocator`: a `Locator` adapter that delegates every port method to a
//! shared `Rc<dyn Locator>`. It lets ONE locator instance be registered into
//! several runtimes/registries at once without cloning it (mirror of
//! `adapters::runtimes::SharedDispatcher` for kernels) — e.g. one `FnLocator`
//! (owning the shared fn registry) serving several path-notebook registries.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::domain::{Locator, LocatorError};

/// A `Locator` that forwards to a shared inner locator.
pub struct SharedLocator {
    inner: Rc<dyn Locator>,
}

impl SharedLocator {
    pub fn new(inner: Rc<dyn Locator>) -> Self {
        SharedLocator { inner }
    }

    /// The shared inner locator.
    pub fn inner(&self) -> &Rc<dyn Locator> {
        &self.inner
    }
}

#[async_trait(?Send)]
impl Locator for SharedLocator {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn descriptor(&self) -> EntityMap {
        self.inner.descriptor()
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        self.inner.locate(reference).await
    }
}
