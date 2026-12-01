//! `OverlayContext` (ADR 0011): answers a fixed set of keys itself (e.g. a
//! dispatcher's `dynrt:dispatcher.*` descriptor/lineage) and delegates everything
//! else to an inner context (e.g. the host `MapContext`). Framework keys in
//! `answers` take precedence — they can never be shadowed by the inner.

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::domain::{Context, EntityMap, KernelDispatcherError};

pub struct OverlayContext {
    pub answers: EntityMap,
    pub inner: Box<dyn Context>,
}

#[async_trait(?Send)]
impl Context for OverlayContext {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError> {
        match self.answers.get(key) {
            Some(value) => Ok(value.reflect_clone()),
            None => self.inner.get(key, args).await,
        }
    }
}
