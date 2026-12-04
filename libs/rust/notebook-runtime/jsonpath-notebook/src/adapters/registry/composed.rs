//! `ComposedPathContentsService`: the ready-made [`PathContentsService`]
//! adapter — a `ComposedPathRegistry<EntityMap>` of references (the curated
//! contents, behind a `RefCell` so the core port's `&self` CRUD works) plus a
//! `ComposedNotebookRuntime` (the one default runtime, which routes itself).
//!
//! It also implements the CORE `ContentsService` port (ADR 0011 amendment 18),
//! so it can be registered into any runtime as a contents overrider:
//! `retrieve({path: "$.x"})` scores the patterns, then proxies the winning
//! reference to the runtime's contents/sources; `save`/`delete({path})`
//! manage the path → reference entries; `list` lists them.

use std::cell::RefCell;

use async_trait::async_trait;
use dyn_rt_jsonpath::adapters::regex_tokenizer::RegexPathTokenizer;
use dyn_rt_jsonpath::{
    ComposedPathRegistry, PathRegistry, PathRegistryError, SetMode, register_path,
};
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::domain::{
    ContentsError, ContentsService as CoreContentsService, EntityMap, NotebookRuntime,
};
use dyn_rt_rust_fn::{FnKernel, FnSource};

use crate::adapters::sources::cell_ref::CellRefSource;
use crate::domain::PathContentsService;

/// The `id()` of the jsonpath contents service.
pub const JSONPATH_CONTENTS_ID: &str = "jsonpath";

/// A jsonpath-notebook contents store + the SHARED default runtime, ready to
/// serve references. jsonpath-notebook owns only the path → reference store
/// and a handle to the runtime (ADR 0011 amendment 11): it registers NO
/// router of its own — `new` takes any `SourceService` + `KernelDispatcher`
/// and registers them into the `ComposedNotebookRuntime` (the one and only
/// runtime), which does the routing itself.
pub struct ComposedPathContentsService {
    registry: RefCell<ComposedPathRegistry<EntityMap>>,
    runtime: ComposedNotebookRuntime,
    default: Option<EntityMap>,
}

impl ComposedPathContentsService {
    /// Register `source` + `dispatcher` into the shared default runtime
    /// (both become its defaults) and wrap them with the path store.
    pub fn new<
        L: dyn_rt_notebook_runtime::domain::SourceService + 'static,
        D: dyn_rt_notebook_runtime::domain::KernelDispatcher + 'static,
    >(
        source: L,
        dispatcher: D,
    ) -> Self {
        ComposedPathContentsService {
            registry: RefCell::new(ComposedPathRegistry::new()),
            runtime: ComposedNotebookRuntime::with(source, dispatcher),
            default: None,
        }
    }

    /// The in-program default: `cell`/`fn` references retrieved by
    /// `CellRefSource` (whose `fn_source` OWNS the fn registry — register
    /// functions on it), cells executed by a plain `FnKernel` (which only
    /// executes the pointer the cell carries; ADR 0011 amendment 15).
    pub fn with_fn(fn_source: FnSource) -> Self {
        Self::with_fn_ports(fn_source, FnKernel::new())
    }

    /// The in-program setup with a custom dispatcher (e.g. an `FnKernel` with
    /// capabilities, or a `SharedDispatcher` sharing one kernel across
    /// registries): same fn registry in the source, your dispatcher executing.
    pub fn with_fn_ports<D: dyn_rt_notebook_runtime::domain::KernelDispatcher + 'static>(
        fn_source: FnSource,
        dispatcher: D,
    ) -> Self {
        Self::new(CellRefSource::with_fn_source(fn_source), dispatcher)
    }

    /// Register a source reference at a JSONPath pattern
    /// (`register_path` parses + canonicalizes; the reference is the value).
    pub fn register_ref(
        &self,
        name: &str,
        path: &str,
        reference: EntityMap,
        mode: SetMode,
    ) -> Result<(), PathRegistryError> {
        let mut result = Ok(());
        self.with_registry_mut(&mut |registry| {
            result = register_path(
                &RegexPathTokenizer,
                registry,
                name,
                path,
                reference.clone(),
                mode,
            );
        });
        result
    }

    /// Set the EXPLICIT default reference — used by `run_at(…, true)` only
    /// when no registered pattern matches. This is the one "default"; a
    /// root-level `$`/`$[*]` registry entry is just a least-specific pattern,
    /// never a default.
    pub fn set_default(&mut self, reference: EntityMap) {
        self.default = Some(reference);
    }

    /// Mutable access to the underlying store (direct `set`/`remove`/…).
    pub fn registry_mut(&mut self) -> &mut ComposedPathRegistry<EntityMap> {
        self.registry.get_mut()
    }

    /// Mutable access to the underlying runtime (swap ports via `set_*`).
    pub fn runtime_mut(&mut self) -> &mut ComposedNotebookRuntime {
        &mut self.runtime
    }
}

#[async_trait(?Send)]
impl CoreContentsService for ComposedPathContentsService {
    fn id(&self) -> &str {
        JSONPATH_CONTENTS_ID
    }

    fn descriptor(&self) -> EntityMap {
        dyn_rt_notebook_runtime::entity_map! {
            "id" => JSONPATH_CONTENTS_ID.to_string(),
            "kind" => "contents".to_string(),
            "schemes" => vec!["path".to_string()],
        }
    }

    /// A path reference `{path: "$.store.book[0].price"}` scores the curated
    /// store and the winning reference is proxied to the runtime's
    /// contents/sources. Any other reference proxies straight through.
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError> {
        match reference.get_str("path") {
            Some(path_text) => {
                let path = dyn_rt_jsonpath::parse_path(&RegexPathTokenizer, path_text);
                let stored = self
                    .resolve_reference(&path, true)
                    .map_err(|err| ContentsError::Adapter(Box::new(err)))?;
                self.runtime().contents().retrieve(&stored).await
            }
            None => self.runtime().contents().retrieve(reference).await,
        }
    }

    /// Save `content` (a reference) under the path pattern in `reference`
    /// (`{path: "$.x"}`); the entry name is the pattern text.
    async fn save(&self, reference: &EntityMap, content: &EntityMap) -> Result<(), ContentsError> {
        let path = reference
            .get_str("path")
            .ok_or_else(|| {
                ContentsError::UnsupportedReference("reference missing 'path'".to_string())
            })?
            .to_string();
        let mut result = Ok(());
        self.with_registry_mut(&mut |registry| {
            result = register_path(
                &RegexPathTokenizer,
                registry,
                &path,
                &path,
                content.clone(),
                SetMode::Override,
            )
            .map_err(|err| ContentsError::Adapter(Box::new(err)));
        });
        result
    }

    /// Delete the entry stored under the path pattern in `reference`
    /// (matched by canonical pattern text, removed by entry name — `save`
    /// names entries by their pattern, `register_ref` by its `name`).
    async fn delete(&self, reference: &EntityMap) -> Result<(), ContentsError> {
        let path = reference
            .get_str("path")
            .ok_or_else(|| {
                ContentsError::UnsupportedReference("reference missing 'path'".to_string())
            })?
            .to_string();
        let mut removed = None;
        self.with_registry_mut(&mut |registry| {
            let name = registry
                .iter()
                .into_iter()
                .find(|entry| entry.pattern.canonical == path || entry.name == path)
                .map(|entry| entry.name.clone());
            if let Some(name) = name {
                removed = registry.remove(&name).map(|_| ());
            }
        });
        removed.ok_or_else(|| ContentsError::NotFound(path))
    }

    /// List the stored path-pattern entries (as `{id: name, path: pattern}`).
    async fn list(&self) -> Result<Vec<EntityMap>, ContentsError> {
        let mut out = Vec::new();
        self.with_registry(&mut |registry| {
            out = registry
                .iter()
                .into_iter()
                .map(|entry| {
                    dyn_rt_notebook_runtime::entity_map! {
                        "id" => entry.name.clone(),
                        "path" => entry.pattern.canonical.clone(),
                    }
                })
                .collect();
        });
        Ok(out)
    }
}

impl PathContentsService for ComposedPathContentsService {
    fn with_registry(&self, f: &mut dyn FnMut(&dyn PathRegistry<EntityMap>)) {
        f(&*self.registry.borrow())
    }

    fn with_registry_mut(&self, f: &mut dyn FnMut(&mut dyn PathRegistry<EntityMap>)) {
        f(&mut *self.registry.borrow_mut())
    }

    fn runtime(&self) -> &dyn NotebookRuntime {
        &self.runtime
    }

    fn default_reference(&self) -> Option<&EntityMap> {
        self.default.as_ref()
    }
}
