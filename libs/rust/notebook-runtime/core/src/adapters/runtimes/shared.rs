//! `SharedDispatcher`: a `KernelDispatcher` adapter that delegates every port
//! method to a shared `Rc<dyn KernelDispatcher>`. It lets ONE kernel instance
//! be registered into several runtimes/registries at once (e.g. schema's
//! validator and converter jsonpath-notebook registries sharing a single
//! `FnKernel`) without cloning the kernel. `execute_events` is delegated
//! explicitly so a wrapped kernel's streaming override is preserved (the
//! trait's provided default would otherwise collapse streaming to one event).

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::domain::{Context, EventSink, KernelDispatcher, KernelDispatcherError, PreparedCell};

/// A `KernelDispatcher` that forwards to a shared inner dispatcher.
pub struct SharedDispatcher {
    inner: Rc<dyn KernelDispatcher>,
}

impl SharedDispatcher {
    pub fn new(inner: Rc<dyn KernelDispatcher>) -> Self {
        SharedDispatcher { inner }
    }

    /// The shared inner dispatcher.
    pub fn inner(&self) -> &Rc<dyn KernelDispatcher> {
        &self.inner
    }
}

#[async_trait(?Send)]
impl KernelDispatcher for SharedDispatcher {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn descriptor(&self) -> EntityMap {
        self.inner.descriptor()
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        self.inner.context().await
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        self.inner.prepare(cell).await
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        self.inner.execute(cell, ctx).await
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        self.inner.execute_events(cell, ctx, sink).await
    }
}

/// `SharedKernel`: a leaf `Kernel` adapter that delegates every port method
/// to a shared `Rc<dyn Kernel>`. It lets ONE kernel instance be registered
/// into several runtimes'/registries' kernel registries at once (e.g. schema's
/// validator and converter jsonpath-notebook registries sharing a single
/// `FnKernel`) without cloning the kernel. `execute_events` is delegated
/// explicitly so a wrapped kernel's streaming override is preserved.
pub struct SharedKernel {
    inner: Rc<dyn crate::domain::Kernel>,
}

impl SharedKernel {
    pub fn new(inner: Rc<dyn crate::domain::Kernel>) -> Self {
        SharedKernel { inner }
    }

    /// The shared inner kernel.
    pub fn inner(&self) -> &Rc<dyn crate::domain::Kernel> {
        &self.inner
    }
}

#[async_trait(?Send)]
impl crate::domain::Kernel for SharedKernel {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn descriptor(&self) -> EntityMap {
        self.inner.descriptor()
    }

    async fn context(&self) -> Result<Box<dyn Context>, crate::domain::KernelError> {
        self.inner.context().await
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, crate::domain::KernelError> {
        self.inner.prepare(cell).await
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, crate::domain::KernelError> {
        self.inner.execute(cell, ctx).await
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn EventSink,
    ) -> Result<EntityMap, crate::domain::KernelError> {
        self.inner.execute_events(cell, ctx, sink).await
    }
}
