//! `MapContext` (ADR 0011): a `Context` over a plain entity map of host
//! capabilities. Not parameterized — `args` is ignored; selector-aware
//! contexts implement their own arg handling. Reserved `dynrt:*` keys are
//! never answered here (they belong to the dispatcher's per-cell context or the
//! kernel adapter's lineage context).

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::adapters::kernel::keys::CTX_DYNRT;
use crate::domain::{CapabilityNotFound, Context, EntityMap, KernelDispatcherError};

pub struct MapContext(pub EntityMap);

impl MapContext {
    pub fn new(capabilities: EntityMap) -> Self {
        MapContext(capabilities)
    }
}

#[async_trait(?Send)]
impl Context for MapContext {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError> {
        let _ = args;
        if key.starts_with(CTX_DYNRT) {
            return Err(KernelDispatcherError::Adapter(Box::new(
                CapabilityNotFound(format!("{key} (reserved framework key)")),
            )));
        }
        match self.0.get(key) {
            Some(value) => Ok(value.reflect_clone()),
            None => Err(KernelDispatcherError::Adapter(Box::new(
                CapabilityNotFound(key.to_string()),
            ))),
        }
    }
}
