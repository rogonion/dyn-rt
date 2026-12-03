//! The FN-REGISTRY extension (ADR 0018): a kernel-level port for registering
//! in-program Rust functions as callable by slug. A WIRE client (VS Code)
//! cannot register native fns — code text cannot carry a closure — it can
//! only INVOKE via `execute_request` + `metadata.dynrt {fn, args}`; the
//! registration door is the in-program one: hold the `Rc<FnKernelBackend>`
//! (or downcast `Box<dyn KernelBackend>` via `KernelBackend::as_any`) and call
//! [`FnRegistry::register_fn`]. Both doors share one registry, like a Python
//! namespace filled by an executed `def`.

use std::rc::Rc;

use dyn_rt_reflect::EntityMap;

use super::error::FnRegistryError;

/// One registered in-program fn: `(args) → result entity` (or an error
/// message). Sync on purpose — the fn kernel is in-process; async work belongs
/// to a server/foreign kernel behind `KernelBackend`.
pub type FnHandler = Rc<dyn Fn(&EntityMap) -> Result<EntityMap, String>>;

/// The kernel-level fn registry extension port. Implemented by the fn
/// backend (`adapters::kernel::fn_backend::FnKernelBackend`); reachable
/// in-program via downcast, and over the wire only for invocation/listing.
pub trait FnRegistry {
    /// Register `slug` → `handler`, requiring the given arg keys on invoke.
    /// Re-registering an existing slug is [`FnRegistryError::FnExists`].
    fn register_fn(
        &self,
        slug: &str,
        required_args: Vec<String>,
        handler: FnHandler,
    ) -> Result<(), FnRegistryError>;

    /// Remove a slug.
    fn unregister_fn(&self, slug: &str) -> Result<(), FnRegistryError>;

    /// All registered slugs (registration order where the impl preserves it).
    fn list_fns(&self) -> Vec<String>;

    /// Whether `slug` is registered.
    fn has_fn(&self, slug: &str) -> bool;

    /// Invoke a registered fn IN-PROCESS (no wire frames): checks the
    /// required args, then calls the handler and returns its result entity.
    /// This is the door a LOCAL `ReferenceExecutor` (path-notebook) uses —
    /// the same registry the wire path (`execute_request` + `dynrt.fn`) runs,
    /// so local and remote execution run the SAME handlers.
    fn invoke_fn(&self, slug: &str, args: &EntityMap) -> Result<EntityMap, FnRegistryError>;
}
