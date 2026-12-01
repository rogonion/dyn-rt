//! VENDOR PROTOCOL EXTENSIONS (ADR 0018): a fourth role-level folder next to
//! `client/`/`server/`/`kernel/`. Extensions add to the base Jupyter protocol
//! without modifying it — vanilla clients never send the vendor `dynrt.*`
//! msg_types and ignore their replies, so an existing VS Code/JupyterLab
//! session is unaffected. Each extension submodule declares the seam it
//! extends (tagged via `wire::declared_side`): `kernel_registry` extends the
//! SERVER hub (dynamic kernel registration/removal/enable — the server does
//! not need to come pre-baked with kernels), `fn_registry` extends the KERNEL
//! backend (in-program fn registration; a wire client can only invoke).
//!
//! The acceptance mechanism: a server adapter holds a list of
//! [`ServerExtension`]s and, before forwarding a shell/control frame to a
//! kernel, offers it to the extensions (`application::extensions::
//! dispatch_extension`). In-program code can instead downcast a
//! `Box<dyn KernelBackend>` via `KernelBackend::as_any` to a typed extension
//! port (e.g. `FnRegistry`) — both doors reach the same registry.

pub mod error;
pub mod fn_registry;
pub mod kernel_registry;

pub use error::{FnRegistryError, KernelRegistryError, ServerExtensionError};
pub use fn_registry::{FnHandler, FnRegistry};
pub use kernel_registry::KernelRegistryProvider;

use async_trait::async_trait;

use crate::domain::models::ExecutionContext;
use crate::domain::wire::JupyterMessage;

/// One vendor extension the SERVER hub accepts. `handle` inspects a
/// shell/control frame; returning `Some(reply)` answers it (the server emits
/// the frame on the same channel), `None` passes it on (to the next extension
/// or to the kernel). Server extensions never touch `ContentsService`/
/// `SessionManager` state directly — they go through their own provider port.
#[async_trait(?Send)]
pub trait ServerExtension {
    /// Stable extension id (the vendor prefix, e.g. `"dynrt"`).
    fn id(&self) -> &str {
        std::any::type_name::<Self>()
    }

    /// Handle one vendor frame. `msg` is the incoming request; the returned
    /// frame should be built with `wire::reply(&msg, …)` so `parent_header`
    /// correlates.
    async fn handle(
        &self,
        msg: &JupyterMessage,
        ctx: &ExecutionContext,
    ) -> Result<Option<JupyterMessage>, ServerExtensionError>;
}
