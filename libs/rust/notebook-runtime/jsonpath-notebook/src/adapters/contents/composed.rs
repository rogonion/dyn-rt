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
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_jsonpath::adapters::regex_tokenizer::RegexPathTokenizer;
use dyn_rt_jsonpath::{
    ComposedPathRegistry, PathRegistry, PathRegistryError, SetMode, register_path,
};
use dyn_rt_notebook_runtime::adapters::runtimes::ComposedNotebookRuntime;
use dyn_rt_notebook_runtime::domain::{
    ContentsError, ContentsService as CoreContentsService, EntityMap, Kernel, NotebookRuntime,
    SourceService,
};

use crate::domain::PathContentsService;

/// The `id()` of the jsonpath contents service.
pub const JSONPATH_CONTENTS_ID: &str = "jsonpath";

/// A jsonpath-notebook contents store + the SHARED default runtime, ready to
/// serve references. jsonpath-notebook owns ONLY the path → reference store
/// (the ContentsService) and a handle to the runtime (ADR 0011 amendments
/// 11/19): it knows NOTHING about sources or kernels in code — `new` takes
/// ANY `SourceService` + `Kernel` (e.g. the rust-fn crate's `FnSource` +
/// `FnKernel`, or a remote source + remote-execution kernel) and registers
/// them into the `ComposedNotebookRuntime` (the one and only runtime), which
/// does the routing itself.
pub struct ComposedPathContentsService {
    registry: RefCell<ComposedPathRegistry<EntityMap>>,
    runtime: Rc<ComposedNotebookRuntime>,
    default: Option<EntityMap>,
}

impl ComposedPathContentsService {
    /// Register `source` + `kernel` into the shared default runtime (both
    /// become its defaults) and wrap them with the path store.
    pub fn new<S: SourceService + 'static, K: Kernel + 'static>(source: S, kernel: K) -> Self {
        Self::with_shared_runtime(Rc::new(ComposedNotebookRuntime::with(source, kernel)))
    }

    /// An EMPTY path store adopting an EXISTING (shared) default runtime —
    /// this is how several consumers (e.g. schema's validator + converter
    /// registries) share ONE `ComposedNotebookRuntime` instance (ADR 0011
    /// amendment 20). Ports are managed through `runtime()` (the registry-like
    /// methods take `&self`).
    pub fn with_shared_runtime(runtime: Rc<ComposedNotebookRuntime>) -> Self {
        ComposedPathContentsService {
            registry: RefCell::new(ComposedPathRegistry::new()),
            runtime,
            default: None,
        }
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

    /// The one default runtime this contents service executes through (shared
    /// via `Rc` when built with `with_shared_runtime`). Manage ports through
    /// its registry-like methods (`register_source` / `register_contents` /
    /// `register_kernel` / `set_default_*`, all `&self`).
    pub fn runtime_rc(&self) -> &Rc<ComposedNotebookRuntime> {
        &self.runtime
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
        &*self.runtime
    }

    fn default_reference(&self) -> Option<&EntityMap> {
        self.default.as_ref()
    }
}
