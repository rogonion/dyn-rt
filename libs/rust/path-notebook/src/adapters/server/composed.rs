//! `ComposedPathNotebookRuntime`: the ready-made [`PathNotebookRegistry`]
//! adapter — a `ComposedPathRegistry<EntityMap>` of references plus a
//! [`ReferenceExecutor`]. `with_channel` wires the common setup: references
//! execute as `execute_request` frames over a client channel (direct to a
//! kernel backend, or through a `ComposedServer`).

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::domain::client::ports::ClientChannel;
use dyn_rt_jupyter_notebook_runtime::domain::models::ExecutionContext;
use dyn_rt_path::adapters::regex_tokenizer::RegexPathTokenizer;
use dyn_rt_path::{ComposedPathRegistry, PathRegistry, PathRegistryError, SetMode, register_path};
use dyn_rt_reflect::EntityMap;

use dyn_rt_jupyter_notebook_runtime::domain::extensions::FnRegistry;

use crate::adapters::client::channel::ChannelReferenceExecutor;
use crate::adapters::client::local::LocalReferenceExecutor;
use crate::domain::{PathNotebookRegistry, ReferenceExecutor};

/// A path-notebook registry + executor, ready to serve references.
pub struct ComposedPathNotebookRuntime {
    registry: ComposedPathRegistry<EntityMap>,
    executor: Rc<dyn ReferenceExecutor>,
    default: Option<EntityMap>,
}

impl ComposedPathNotebookRuntime {
    pub fn new(executor: Rc<dyn ReferenceExecutor>) -> Self {
        ComposedPathNotebookRuntime {
            registry: ComposedPathRegistry::new(),
            executor,
            default: None,
        }
    }

    /// The REMOTE wiring: execute references as frames over a connected client
    /// channel (in-program direct mode, or over a `ComposedServer`).
    pub fn with_channel(channel: Box<dyn ClientChannel>, ctx: ExecutionContext) -> Self {
        Self::new(Rc::new(ChannelReferenceExecutor::new(channel, ctx)))
    }

    /// The LOCAL wiring: execute `fn` references as direct in-process calls
    /// against the given fn registry (no frames, no server).
    pub fn with_local(fns: Rc<dyn FnRegistry>) -> Self {
        Self::new(Rc::new(LocalReferenceExecutor::new(fns)))
    }

    /// Register a reference at a JSONPath pattern (`register_path` parses +
    /// canonicalizes; the reference is the value).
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
}

impl PathNotebookRegistry for ComposedPathNotebookRuntime {
    fn registry(&self) -> &dyn PathRegistry<EntityMap> {
        &self.registry
    }

    fn executor(&self) -> &dyn ReferenceExecutor {
        &*self.executor
    }

    fn default_reference(&self) -> Option<&EntityMap> {
        self.default.as_ref()
    }
}
