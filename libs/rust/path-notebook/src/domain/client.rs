//! The CLIENT face of path-notebook (mirrors jupyter-notebook-runtime's
//! `domain::client`): the [`ReferenceExecutor`] port — execute ONE reference
//! by sending it as protocol frames through the server to a kernel. Adapters:
//! `adapters::client::channel::ChannelReferenceExecutor`.

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use super::reference::PathNotebookError;

/// Executes ONE reference. The adapter turns the reference into protocol
/// frames (see `super::kernel::reference_request`) over a client channel to
/// the server and returns the result entity from the correlated reply.
#[async_trait(?Send)]
pub trait ReferenceExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError>;
}
