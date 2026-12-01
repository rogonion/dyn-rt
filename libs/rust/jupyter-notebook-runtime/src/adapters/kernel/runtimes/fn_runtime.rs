//! `FnRuntime` (ADR 0011): the in-program Rust FUNCTION runtime as a ready
//! composition — a bundle of the standalone [`FnLocator`] and [`FnKernel`]
//! ports (kept as separate public fields, so a polyglot runtime can mix them
//! with other locators/kernels and route on their `id()`s).
//!
//! Usage: `FnRuntime::new().register("add", &["a", "b"], handler(…))
//! .with_capability("app.name", "…").into_runtime()` → a `NotebookRuntime`
//! whose `run({fn: "add", args: {…}})` executes the registered function.

use dyn_rt_reflect::Reflect;

use crate::adapters::kernel::fn_kernel::FnKernel;
use crate::adapters::kernel::fn_locator::{FN_ID, FnLocator};
use crate::adapters::kernel::runtimes::Handler;
use crate::adapters::kernel::runtimes::composed::ComposedNotebookRuntime;

pub use crate::adapters::kernel::fn_kernel::{FnEntry, FnError};
pub use crate::adapters::kernel::fn_locator::{REF_ARGS, REF_FN};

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

    pub fn register(
        mut self,
        slug: &str,
        required_args: &[&str],
        handler: Box<dyn Handler>,
    ) -> Self {
        self.kernel = self.kernel.register(slug, required_args, handler);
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
        ComposedNotebookRuntime::new(self.locator, self.kernel)
    }
}

impl Default for FnRuntime {
    fn default() -> Self {
        Self::new()
    }
}
