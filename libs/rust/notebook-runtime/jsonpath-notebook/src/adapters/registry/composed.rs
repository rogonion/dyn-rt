//! `ComposedPathNotebookRuntime`: the ready-made [`PathNotebookRegistry`]
//! adapter — a `ComposedPathRegistry<EntityMap>` of references plus a
//! `ComposedNotebookRuntime` (the one default runtime, which does the hint
//! routing itself).

use dyn_rt_jsonpath::adapters::regex_tokenizer::RegexPathTokenizer;
use dyn_rt_jsonpath::{
    ComposedPathRegistry, PathRegistry, PathRegistryError, SetMode, register_path,
};
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::domain::{EntityMap, NotebookRuntime};
use dyn_rt_rust_fn::{FnKernel, FnLocator};

use crate::adapters::locators::cell_ref::CellRefLocator;
use crate::domain::PathNotebookRegistry;

/// A jsonpath-notebook registry + the SHARED default runtime, ready to serve
/// references. jsonpath-notebook owns only the path → reference registry and a
/// handle to the runtime (ADR 0011 amendment 11): it registers NO router of
/// its own — `new` takes any `Locator` + `KernelDispatcher` and registers
/// them into the `ComposedNotebookRuntime` (the one and only runtime), which
/// does the routing itself.
pub struct ComposedPathNotebookRuntime {
    registry: ComposedPathRegistry<EntityMap>,
    runtime: ComposedNotebookRuntime,
    default: Option<EntityMap>,
}

impl ComposedPathNotebookRuntime {
    /// Register `locator` + `dispatcher` into the shared default runtime
    /// (both become its defaults) and wrap them with the path registry.
    pub fn new<
        L: dyn_rt_notebook_runtime::domain::Locator + 'static,
        D: dyn_rt_notebook_runtime::domain::KernelDispatcher + 'static,
    >(
        locator: L,
        dispatcher: D,
    ) -> Self {
        ComposedPathNotebookRuntime {
            registry: ComposedPathRegistry::new(),
            runtime: ComposedNotebookRuntime::with(locator, dispatcher),
            default: None,
        }
    }

    /// The in-program default: `cell`/`fn` references located by
    /// `CellRefLocator` (whose `fn_locator` OWNS the fn registry — register
    /// functions on it), cells executed by a plain `FnKernel` (which only
    /// executes the pointer the cell carries; ADR 0011 amendment 15).
    pub fn with_fn(fn_locator: FnLocator) -> Self {
        Self::with_fn_ports(fn_locator, FnKernel::new())
    }

    /// The in-program setup with a custom dispatcher (e.g. an `FnKernel` with
    /// capabilities, or a `SharedDispatcher` sharing one kernel across
    /// registries): same fn registry in the locator, your dispatcher executing.
    pub fn with_fn_ports<D: dyn_rt_notebook_runtime::domain::KernelDispatcher + 'static>(
        fn_locator: FnLocator,
        dispatcher: D,
    ) -> Self {
        Self::new(CellRefLocator::with_fn_locator(fn_locator), dispatcher)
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
