//! `ComposedPathNotebookRuntime`: the ready-made [`PathNotebookRegistry`]
//! adapter — a `ComposedPathRegistry<EntityMap>` of references plus a
//! `ComposedNotebookRuntime`, wired to the ref/polyglot adapters by default.

use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_kernel::FnKernel;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_locator::FN_ID;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::ComposedNotebookRuntime;
use dyn_rt_jupyter_notebook_runtime::domain::{EntityMap, NotebookRuntime};
use dyn_rt_path::adapters::regex_tokenizer::RegexPathTokenizer;
use dyn_rt_path::{ComposedPathRegistry, PathRegistry, PathRegistryError, SetMode, register_path};

use super::cell_ref::{CELL_REF_ID, CellRefLocator};
use super::polyglot::{PolyglotKernelDispatcher, PolyglotLocator};
use crate::domain::PathNotebookRegistry;

/// A path-notebook registry + runtime, ready to serve references.
///
/// `new` takes any `Locator` + `KernelDispatcher`; `with_fn_kernel` wires the
/// common in-program setup: a `PolyglotLocator` over `CellRefLocator`
/// (serving `cell` and `fn` references) and a `PolyglotKernelDispatcher`
/// defaulting to the given `FnKernel`.
pub struct ComposedPathNotebookRuntime {
    registry: ComposedPathRegistry<EntityMap>,
    runtime: ComposedNotebookRuntime,
    default: Option<EntityMap>,
}

impl ComposedPathNotebookRuntime {
    pub fn new<
        L: dyn_rt_jupyter_notebook_runtime::domain::Locator + 'static,
        D: dyn_rt_jupyter_notebook_runtime::domain::KernelDispatcher + 'static,
    >(
        locator: L,
        dispatcher: D,
    ) -> Self {
        ComposedPathNotebookRuntime {
            registry: ComposedPathRegistry::new(),
            runtime: ComposedNotebookRuntime::new(locator, dispatcher),
            default: None,
        }
    }

    /// The in-program default: `cell`/`fn` references located by
    /// `CellRefLocator`, cells executed by `fn_kernel` (fn slug registry).
    pub fn with_fn_kernel(fn_kernel: FnKernel) -> Self {
        let locator = PolyglotLocator::new()
            .register(CellRefLocator::new())
            .with_default(CELL_REF_ID);
        let dispatcher = PolyglotKernelDispatcher::new()
            .register(fn_kernel)
            .with_default(FN_ID);
        Self::new(locator, dispatcher)
    }

    /// Register a locator reference at a JSONPath pattern
    /// (`register_path` parses + canonicalizes; the reference is the value).
    pub fn register_ref(
        &mut self,
        name: &str,
        path: &str,
        reference: EntityMap,
        mode: SetMode,
    ) -> Result<(), PathRegistryError> {
        register_path(
            &RegexPathTokenizer,
            &mut self.registry,
            name,
            path,
            reference,
            mode,
        )
    }

    /// Set the EXPLICIT default reference — used by `run_at(…, true)` only
    /// when no registered pattern matches. This is the one "default"; a
    /// root-level `$`/`$[*]` registry entry is just a least-specific pattern,
    /// never a default.
    pub fn set_default(&mut self, reference: EntityMap) {
        self.default = Some(reference);
    }

    /// Mutable access to the underlying registry (direct `set`/`remove`/…).
    pub fn registry_mut(&mut self) -> &mut ComposedPathRegistry<EntityMap> {
        &mut self.registry
    }

    /// Mutable access to the underlying runtime (swap ports via `set_*`).
    pub fn runtime_mut(&mut self) -> &mut ComposedNotebookRuntime {
        &mut self.runtime
    }
}

impl PathNotebookRegistry for ComposedPathNotebookRuntime {
    fn registry(&self) -> &dyn PathRegistry<EntityMap> {
        &self.registry
    }

    fn runtime(&self) -> &dyn NotebookRuntime {
        &self.runtime
    }

    fn default_reference(&self) -> Option<&EntityMap> {
        self.default.as_ref()
    }
}
