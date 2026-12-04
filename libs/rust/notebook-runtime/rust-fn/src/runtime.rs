//! `FnRuntime` (ADR 0011): the in-program Rust FUNCTION runtime as a ready
//! composition — a bundle of the standalone [`FnLocator`] (which OWNS the fn
//! registry; amendment 15) and [`FnKernel`] (pure execution of the cell-carried
//! pointer), kept as separate public fields so a registry runtime can mix them
//! with other locators/kernels and route on their `id()`s.
//!
//! Usage: `FnRuntime::new().register("add", &["a", "b"], handler(…))
//! .with_capability("app.name", "…").into_runtime()` → a `NotebookRuntime`
//! whose `run({fn: "add", args: {…}})` executes the registered function.

use dyn_rt_reflect::Reflect;

use crate::kernel::FnKernel;
use crate::locator::{FN_ID, FnLocator};
use dyn_rt_notebook_runtime::adapters::runtimes::Handler;
use dyn_rt_notebook_runtime::adapters::runtimes::composed::ComposedNotebookRuntime;

pub use crate::registry::{FnEntry, FnError, FnRegistry};
pub use dyn_rt_notebook_runtime::adapters::keys::{REF_ARGS, REF_FN};

pub struct FnRuntime {
    pub locator: FnLocator,
    pub kernel: FnKernel,
}

impl FnRuntime {
    pub fn new() -> Self {
        FnRuntime {
            locator: FnLocator::new(),
            kernel: FnKernel::new(),
        }
    }

    /// Register a function in the locator's (shared) fn registry.
    pub fn register(
        mut self,
        slug: &str,
        required_args: &[&str],
        handler: Box<dyn Handler>,
    ) -> Self {
        self.locator = self.locator.register(slug, required_args, handler);
        self
    }

    pub fn with_capability<T: Reflect + 'static>(mut self, key: &str, value: T) -> Self {
        self.kernel = self.kernel.with_capability(key, value);
        self
    }

    pub fn id(&self) -> &str {
        FN_ID
    }

    pub fn into_runtime(self) -> ComposedNotebookRuntime {
        ComposedNotebookRuntime::with(self.locator, self.kernel)
    }
}

impl Default for FnRuntime {
    fn default() -> Self {
        Self::new()
    }
}
