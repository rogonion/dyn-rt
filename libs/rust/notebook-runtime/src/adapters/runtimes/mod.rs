//! Complete notebook-runtime compositions (all ports wired in one place),
//! one file per composition. `composed` is the reference `NotebookRuntime`
//! provider adapter; `testkit` is the in-memory mock; `fn_runtime` is the
//! in-program Rust function runtime (`FnLocator` + `FnKernel`, also usable
//! standalone inside a polyglot runtime).

pub mod composed;
pub mod fn_runtime;
pub mod testkit;

pub use crate::adapters::kernels::fn_kernel::{FnEntry, FnError, FnKernel};
pub use crate::adapters::locators::fn_locator::{FN_ID, FnLocator, REF_ARGS, REF_FN};
pub use composed::ComposedNotebookRuntime;
pub use fn_runtime::FnRuntime;

use async_trait::async_trait;

use crate::domain::{Context, EntityMap, KernelDispatcherError};

/// A callable handler — the CONSTANT function signature every in-program
/// function (callable cell) must have: `(ctx, args) → result entity`. Shared
/// by the fn runtime's registry and the testkit.
#[async_trait(?Send)]
pub trait Handler {
    async fn call(
        &self,
        ctx: &dyn Context,
        args: &EntityMap,
    ) -> Result<EntityMap, KernelDispatcherError>;
}

/// Wrap a synchronous closure as a boxed [`Handler`].
pub fn handler<F>(f: F) -> Box<dyn Handler>
where
    F: Fn(&dyn Context, &EntityMap) -> Result<EntityMap, KernelDispatcherError> + 'static,
{
    struct FnHandler<F>(F);
    #[async_trait(?Send)]
    impl<F> Handler for FnHandler<F>
    where
        F: Fn(&dyn Context, &EntityMap) -> Result<EntityMap, KernelDispatcherError>,
    {
        async fn call(
            &self,
            ctx: &dyn Context,
            args: &EntityMap,
        ) -> Result<EntityMap, KernelDispatcherError> {
            (self.0)(ctx, args)
        }
    }
    Box::new(FnHandler(f))
}
