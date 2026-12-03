//! The [`Context`] PORT: the execution environment a dispatcher provides.
//! The context is dispatcher-provided, so its lookup error is the
//! dispatcher's ([`super::dispatcher::KernelDispatcherError`]).

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect};

use super::dispatcher::KernelDispatcherError;
use crate::domain::error::CapabilityNotFound;

/// The execution environment a dispatcher provides. Capability lookups are
/// explicit: a miss is an error ([`CapabilityNotFound`]), never a silent
/// default. `args` parameterizes the lookup (e.g. `dynrt:dispatcher.cell` with
/// `{"id": …}`; `dom.element` with `{"selector": …}`). Reserved `dynrt:*`
/// keys are framework lineage (dispatcher); everything else is a host
/// capability, typically carried via `Native`.
#[async_trait(?Send)]
pub trait Context {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError>;
}

/// The default context: every lookup is [`CapabilityNotFound`].
pub struct EmptyContext;

#[async_trait(?Send)]
impl Context for EmptyContext {
    async fn get(
        &self,
        key: &str,
        _args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError> {
        Err(KernelDispatcherError::Adapter(Box::new(
            CapabilityNotFound(key.to_string()),
        )))
    }
}
