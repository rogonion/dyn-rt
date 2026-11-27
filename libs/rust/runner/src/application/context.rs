//! `ScopedContext` (ADR 0011): the runner's wrapper over the kernel-provided
//! context. It answers the runner-owned reserved keys itself —
//! [`CTX_CELL`](crate::domain::keys::CTX_CELL) and
//! [`CTX_RUN`](crate::domain::keys::CTX_RUN) — and delegates everything else
//! (host capabilities, `dynrt:hooks`, `dynrt:kernel.*` lineage) to the inner
//! context, so the reserved framework keys can never be shadowed.

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::domain::keys::{CTX_CELL, CTX_RUN};
use crate::domain::{BoxFuture, Context, EntityMap, KernelError, RunInfo, box_reflect};

pub struct ScopedContext<'a> {
    pub inner: &'a dyn Context,
    pub cell: &'a EntityMap,
    pub run: &'a RunInfo,
}

#[async_trait(?Send)]
impl Context for ScopedContext<'_> {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelError> {
        match key {
            CTX_CELL => Ok(self.cell.reflect_clone()),
            CTX_RUN => Ok(box_reflect(self.run.to_entity())),
            _ => self.inner.get(key, args).await,
        }
    }
}

/// Convenience: `ctx.get` as a boxed future (adapters driving their own
/// hook loops can reuse this shape).
pub fn ctx_get<'a>(
    ctx: &'a dyn Context,
    key: &'a str,
    args: Option<&'a EntityMap>,
) -> BoxFuture<'a, Result<Box<dyn Reflect>, KernelError>> {
    ctx.get(key, args)
}
