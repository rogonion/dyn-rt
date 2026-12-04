//! `ComposedNotebookRuntime` (ADR 0011, amendment 11): the DEFAULT runtime —
//! pure coordination (`locate → dispatch → execute/report`) over REGISTRIES
//! of sources and kernels that it owns. It implements `SourceService` and
//! `KernelDispatcher` itself, routing by the extended-nbformat hints, and
//! exposes all three port references; `NotebookRuntime::source()` /
//! `dispatcher()` return the runtime itself, so `run` = locate (routed) +
//! execute (routed).
//!
//! Routing hints (reference → cell via `metadata.dynrt.*`, array order =
//! importance): ordered id hints `sources` / `kernels`, then `scheme`
//! (sources' `descriptor().schemes`), then `language` (descriptor
//! `languages`), then ordered `tags` (descriptor `tags`), then ordered
//! `capabilities` (descriptor `capabilities`), then the default port. The
//! resolved ids are stamped back into the cell (`metadata.dynrt.source` /
//! `.kernel`) so `execute` re-reads the resolution from `prepare`.
//!
//! The registry-like `NotebookRuntime::register_*` / `unregister_*` /
//! `list_*` / `set_default_*` methods are implemented here (the port's
//! default bodies are `NotImplemented`). `new()` starts empty; `with(source,
//! dispatcher)` registers one of each and makes them the defaults.
//! `set_cell_executor` swaps in a custom executor (caching, metering,
//! DAG-driving, …) without touching the registries.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::adapters::keys::{
    DESC_CAPABILITIES, DESC_LANGUAGES, DESC_SCHEMES, DESC_TAGS, REF_CAPABILITIES, REF_CONTENT,
    REF_CONTENTS, REF_KERNELS, REF_LANGUAGE, REF_SCHEME, REF_SOURCES, REF_TAGS,
};
use crate::domain::nbformat::{
    CELL_METADATA, DYNRT_CAPABILITIES, DYNRT_CONTENT, DYNRT_CONTENTS, DYNRT_KERNEL, DYNRT_KERNELS,
    DYNRT_LANGUAGE, DYNRT_METADATA, DYNRT_SOURCE, DYNRT_SOURCES, DYNRT_TAGS, kernel_id_of,
    set_dynrt,
};
use crate::domain::ports::channel::EventSink;
use crate::domain::{
    ContentsError, ContentsService, Context, EmptyContext, KernelDispatcher, KernelDispatcherError,
    NotebookCellExecutor, NotebookRuntime, NotebookRuntimeError, PreparedCell, SourceError,
    SourceService,
};

/// Extract a `Vec<String>` prop from an entity (hints, schemes, tags, …).
fn str_vec(value: Option<&dyn Reflect>) -> Vec<String> {
    value
        .and_then(|v| v.reflect_as_any().downcast_ref::<Vec<String>>())
        .cloned()
        .unwrap_or_default()
}

/// The cell's `metadata.dynrt` entity, if present.
fn dynrt_of(cell: &EntityMap) -> Option<EntityMap> {
    cell.get(CELL_METADATA)
        .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
        .and_then(|m| m.get(DYNRT_METADATA))
        .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
        .cloned()
}

/// Remove `key` from the cell's `metadata.dynrt` (consume a routing hint
/// before delegating).
fn remove_dynrt(cell: &mut EntityMap, key: &str) {
    if let Some(metadata) = cell
        .get_mut(CELL_METADATA)
        .and_then(|m| m.reflect_as_any_mut().downcast_mut::<EntityMap>())
    {
        if let Some(dynrt) = metadata
            .get_mut(DYNRT_METADATA)
            .and_then(|d| d.reflect_as_any_mut().downcast_mut::<EntityMap>())
        {
            dynrt.remove(key);
        }
    }
}

/// Copy the reference's routing hints into the cell's `metadata.dynrt`, so
/// they track all the way to `execute`.
fn stamp_hints(cell: &mut EntityMap, reference: &EntityMap) {
    for (ref_key, cell_key) in [
        (REF_SOURCES, DYNRT_SOURCES),
        (REF_CONTENTS, DYNRT_CONTENTS),
        (REF_KERNELS, DYNRT_KERNELS),
        (REF_TAGS, DYNRT_TAGS),
        (REF_CAPABILITIES, DYNRT_CAPABILITIES),
        (REF_LANGUAGE, DYNRT_LANGUAGE),
    ] {
        if let Some(value) = reference.get(ref_key) {
            set_dynrt(cell, cell_key, value.reflect_clone());
        }
    }
}

/// The default runtime: registries of sources, contents services, and kernels
/// + coordination.
pub struct ComposedNotebookRuntime {
    sources: Vec<(String, Box<dyn SourceService>)>,
    default_source: Option<String>,
    contents: Vec<(String, Rc<dyn ContentsService>)>,
    default_contents: Option<String>,
    kernels: Vec<(String, Rc<dyn KernelDispatcher>)>,
    default_kernel: Option<String>,
    custom_executor: Option<Box<dyn NotebookCellExecutor>>,
}

impl ComposedNotebookRuntime {
    /// An empty runtime — register sources/contents/kernels via the port methods.
    pub fn new() -> Self {
        ComposedNotebookRuntime {
            sources: Vec::new(),
            default_source: None,
            contents: Vec::new(),
            default_contents: None,
            kernels: Vec::new(),
            default_kernel: None,
            custom_executor: None,
        }
    }

    /// Register one source + one kernel and make them the defaults.
    pub fn with<L: SourceService + 'static, D: KernelDispatcher + 'static>(
        source: L,
        dispatcher: D,
    ) -> Self {
        let mut runtime = Self::new();
        let source_id = source.id().to_string();
        let kernel_id = dispatcher.id().to_string();
        runtime.default_source = Some(source_id.clone());
        runtime.sources.push((source_id, Box::new(source)));
        runtime.default_kernel = Some(kernel_id.clone());
        runtime.kernels.push((kernel_id, Rc::new(dispatcher)));
        runtime
    }

    /// Register one contents service + one source + one kernel, making them
    /// the defaults (the contents service curates references; lookups fall
    /// back to the source registry when no contents service claims them).
    pub fn with_contents<
        C: ContentsService + 'static,
        L: SourceService + 'static,
        D: KernelDispatcher + 'static,
    >(
        contents: C,
        source: L,
        dispatcher: D,
    ) -> Self {
        let mut runtime = Self::with(source, dispatcher);
        let contents_id = contents.id().to_string();
        runtime.default_contents = Some(contents_id.clone());
        runtime.contents.push((contents_id, Rc::new(contents)));
        runtime
    }

    fn find_source(&self, id: &str) -> Option<&dyn SourceService> {
        self.sources
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, source)| &**source as &dyn SourceService)
    }

    fn find_contents(&self, id: &str) -> Option<Rc<dyn ContentsService>> {
        self.contents
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, contents)| contents.clone())
    }

    fn find_kernel(&self, id: &str) -> Option<Rc<dyn KernelDispatcher>> {
        self.kernels
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, kernel)| kernel.clone())
    }

    /// Pick the contents service for `reference`: ordered `contents` id
    /// hints, then the single `content` hint, then scheme, then default.
    /// `None` = no contents service claims it (caller falls back to sources).
    fn pick_contents(&self, reference: &EntityMap) -> Option<(Rc<dyn ContentsService>, String)> {
        // 1. ordered contents-id hints
        for hint in str_vec(reference.get(REF_CONTENTS)) {
            if let Some(contents) = self.find_contents(&hint) {
                return Some((contents, hint));
            }
        }
        // 2. single content hint
        if let Some(hint) = reference.get_str(REF_CONTENT) {
            if let Some(contents) = self.find_contents(hint) {
                return Some((contents, hint.to_string()));
            }
        }
        // 3. scheme match against each contents service's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (id, contents) in &self.contents {
                if str_vec(contents.descriptor().get(DESC_SCHEMES))
                    .iter()
                    .any(|s| s.as_str() == scheme)
                {
                    return Some((contents.clone(), id.clone()));
                }
            }
        }
        // 4. default
        if let Some(default) = &self.default_contents {
            if let Some(contents) = self.find_contents(default) {
                return Some((contents, default.clone()));
            }
        }
        None
    }

    /// Pick the source for `reference`: ordered id hints, then scheme, then
    /// language, then ordered tags, then ordered capabilities, then default.
    fn pick_locator(
        &self,
        reference: &EntityMap,
    ) -> Result<(&dyn SourceService, String), SourceError> {
        // 1. ordered source-id hints
        for hint in str_vec(reference.get(REF_SOURCES)) {
            if let Some(source) = self.find_source(&hint) {
                return Ok((source, hint));
            }
        }
        // 2. scheme match against each source's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (id, source) in &self.sources {
                if str_vec(source.descriptor().get(DESC_SCHEMES))
                    .iter()
                    .any(|s| s.as_str() == scheme)
                {
                    return Ok((&**source, id.clone()));
                }
            }
        }
        // 3. language match against descriptor languages
        if let Some(language) = reference.get_str(REF_LANGUAGE) {
            for (id, source) in &self.sources {
                if str_vec(source.descriptor().get(DESC_LANGUAGES))
                    .iter()
                    .any(|l| l.as_str() == language)
                {
                    return Ok((&**source, id.clone()));
                }
            }
        }
        // 4. ordered tag hints against descriptor tags (order = importance)
        for tag in str_vec(reference.get(REF_TAGS)) {
            for (id, source) in &self.sources {
                if str_vec(source.descriptor().get(DESC_TAGS))
                    .iter()
                    .any(|t| t.as_str() == tag)
                {
                    return Ok((&**source, id.clone()));
                }
            }
        }
        // 5. ordered capability hints against descriptor capabilities
        for cap in str_vec(reference.get(REF_CAPABILITIES)) {
            for (id, source) in &self.sources {
                if str_vec(source.descriptor().get(DESC_CAPABILITIES))
                    .iter()
                    .any(|c| c.as_str() == cap)
                {
                    return Ok((&**source, id.clone()));
                }
            }
        }
        // 6. default
        if let Some(default) = &self.default_source {
            if let Some(source) = self.find_source(default) {
                return Ok((source, default.clone()));
            }
        }
        Err(SourceError::UnsupportedReference(format!(
            "no source for reference (scheme {scheme:?}, hints {:?})",
            str_vec(reference.get(REF_SOURCES))
        )))
    }

    /// Pick the kernel for `cell`: ordered `dynrt.kernels` hints, then the
    /// `dynrt.kernel` hint, then language, then ordered tags, then default.
    fn pick_kernel(
        &self,
        cell: &EntityMap,
    ) -> Result<(String, Rc<dyn KernelDispatcher>), KernelDispatcherError> {
        let dynrt = dynrt_of(cell);
        // 1. ordered kernel hints on the cell
        if let Some(dynrt) = &dynrt {
            for hint in str_vec(dynrt.get(DYNRT_KERNELS)) {
                if let Some(kernel) = self.find_kernel(&hint) {
                    return Ok((hint, kernel));
                }
            }
        }
        // 2. the kernel hint — a hint naming an UNREGISTERED kernel is an
        // explicit resolution failure
        if let Some(hint) = kernel_id_of(cell) {
            if let Some(kernel) = self.find_kernel(hint) {
                return Ok((hint.to_string(), kernel));
            }
            return Err(KernelDispatcherError::NotFound(format!(
                "cell requests kernel {hint:?}; not registered in this runtime"
            )));
        }
        // 3. language match against kernel descriptor languages
        if let Some(language) = dynrt.as_ref().and_then(|d| d.get_str(DYNRT_LANGUAGE)) {
            for (id, kernel) in &self.kernels {
                if str_vec(kernel.descriptor().get(DESC_LANGUAGES))
                    .iter()
                    .any(|l| l.as_str() == language)
                {
                    return Ok((id.clone(), kernel.clone()));
                }
            }
        }
        // 4. ordered tag hints (order = importance)
        if let Some(dynrt) = &dynrt {
            for tag in str_vec(dynrt.get(DYNRT_TAGS)) {
                for (id, kernel) in &self.kernels {
                    if str_vec(kernel.descriptor().get(DESC_TAGS))
                        .iter()
                        .any(|t| t.as_str() == tag)
                    {
                        return Ok((id.clone(), kernel.clone()));
                    }
                }
            }
        }
        // 5. default
        if let Some(default) = &self.default_kernel {
            if let Some(kernel) = self.find_kernel(default) {
                return Ok((default.clone(), kernel));
            }
        }
        Err(KernelDispatcherError::NotFound(
            "no kernel for cell (no hints, no default)".to_string(),
        ))
    }
}

impl Default for ComposedNotebookRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl SourceService for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let (source, id) = self.pick_locator(reference)?;
        let mut cell = source.retrieve(reference).await?;
        stamp_hints(&mut cell, reference);
        set_dynrt(&mut cell, DYNRT_SOURCE, box_reflect(id));
        Ok(cell)
    }
}

#[async_trait(?Send)]
impl ContentsService for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    /// Curated lookup first (registered contents services, by hints/scheme/
    /// default), falling back to the source registry — a contents service
    /// curates references and proxies the fetch to the source that owns the
    /// cell (remote or local, mixed).
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError> {
        if let Some((contents, id)) = self.pick_contents(reference) {
            match contents.retrieve(reference).await {
                Ok(mut cell) => {
                    stamp_hints(&mut cell, reference);
                    set_dynrt(&mut cell, DYNRT_CONTENT, box_reflect(id));
                    return Ok(cell);
                }
                // no curated entry — fall through to the sources
                Err(ContentsError::NotFound(_)) | Err(ContentsError::UnsupportedReference(_)) => {}
                Err(err) => return Err(err),
            }
        }
        let cell = SourceService::retrieve(self, reference).await?;
        Ok(cell)
    }

    async fn save(&self, reference: &EntityMap, content: &EntityMap) -> Result<(), ContentsError> {
        let (contents, _) = self
            .pick_contents(reference)
            .ok_or_else(|| ContentsError::NotFound("no contents service registered".to_string()))?;
        contents.save(reference, content).await
    }

    async fn delete(&self, reference: &EntityMap) -> Result<(), ContentsError> {
        let (contents, _) = self
            .pick_contents(reference)
            .ok_or_else(|| ContentsError::NotFound("no contents service registered".to_string()))?;
        contents.delete(reference).await
    }

    async fn list(&self) -> Result<Vec<EntityMap>, ContentsError> {
        // fan out to all registered contents services, concatenated
        let mut out = Vec::new();
        for (_, contents) in &self.contents {
            out.extend(contents.list().await?);
        }
        Ok(out)
    }
}

#[async_trait(?Send)]
impl KernelDispatcher for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        match &self.default_kernel {
            Some(default) => match self.find_kernel(default) {
                Some(kernel) => kernel.context().await,
                None => Ok(Box::new(EmptyContext)),
            },
            None => Ok(Box::new(EmptyContext)),
        }
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        let (id, kernel) = self.pick_kernel(cell)?;
        // the router consumed the routing hint — delegate without it, then
        // stamp the RESOLVED registration id itself
        let mut routed = cell.clone();
        remove_dynrt(&mut routed, DYNRT_KERNEL);
        let mut prepared = kernel.prepare(&routed).await?;
        set_dynrt(&mut prepared.cell, DYNRT_KERNEL, box_reflect(id));
        Ok(prepared)
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let resolved = kernel_id_of(cell).ok_or_else(|| {
            KernelDispatcherError::NotFound(
                "cell has no resolved metadata.dynrt.kernel; prepare first".to_string(),
            )
        })?;
        let kernel = self.find_kernel(resolved).ok_or_else(|| {
            KernelDispatcherError::NotFound(format!(
                "resolved kernel {resolved:?} not registered in this runtime"
            ))
        })?;
        kernel.execute(cell, ctx).await
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let resolved = kernel_id_of(cell).ok_or_else(|| {
            KernelDispatcherError::NotFound(
                "cell has no resolved metadata.dynrt.kernel; prepare first".to_string(),
            )
        })?;
        let kernel = self.find_kernel(resolved).ok_or_else(|| {
            KernelDispatcherError::NotFound(format!(
                "resolved kernel {resolved:?} not registered in this runtime"
            ))
        })?;
        kernel.execute_events(cell, ctx, sink).await
    }
}

#[async_trait(?Send)]
impl NotebookRuntime for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    fn source(&self) -> &dyn SourceService {
        self
    }

    fn contents(&self) -> &dyn ContentsService {
        self
    }

    fn dispatcher(&self) -> &dyn KernelDispatcher {
        self
    }

    fn cell_executor(&self) -> &dyn NotebookCellExecutor {
        match &self.custom_executor {
            Some(executor) => &**executor,
            None => self,
        }
    }

    fn set_source(&mut self, source: Box<dyn SourceService>) {
        // register (override same id) + make default
        let id = source.id().to_string();
        self.sources.retain(|(existing, _)| existing != &id);
        self.sources.push((id.clone(), source));
        self.default_source = Some(id);
    }

    fn set_contents(&mut self, contents: Box<dyn ContentsService>) {
        let id = contents.id().to_string();
        let contents: Rc<dyn ContentsService> = Rc::from(contents);
        self.contents.retain(|(existing, _)| existing != &id);
        self.contents.push((id.clone(), contents));
        self.default_contents = Some(id);
    }

    fn set_dispatcher(&mut self, dispatcher: Box<dyn KernelDispatcher>) {
        let id = dispatcher.id().to_string();
        let kernel: Rc<dyn KernelDispatcher> = Rc::from(dispatcher);
        self.kernels.retain(|(existing, _)| existing != &id);
        self.kernels.push((id.clone(), kernel));
        self.default_kernel = Some(id);
    }

    fn set_cell_executor(&mut self, executor: Box<dyn NotebookCellExecutor>) {
        self.custom_executor = Some(executor);
    }

    fn register_source(
        &mut self,
        source: Box<dyn SourceService>,
    ) -> Result<(), NotebookRuntimeError> {
        let id = source.id().to_string();
        self.sources.retain(|(existing, _)| existing != &id);
        self.sources.push((id, source));
        Ok(())
    }

    fn unregister_source(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        let before = self.sources.len();
        self.sources.retain(|(existing, _)| existing != id);
        if self.sources.len() == before {
            return Err(NotebookRuntimeError::Source(SourceError::NotFound(
                id.to_string(),
            )));
        }
        if self.default_source.as_deref() == Some(id) {
            self.default_source = None;
        }
        Ok(())
    }

    fn list_sources(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self
            .sources
            .iter()
            .map(|(_, source)| source.descriptor())
            .collect())
    }

    fn set_default_source(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.find_source(id).is_none() {
            return Err(NotebookRuntimeError::Source(SourceError::NotFound(
                id.to_string(),
            )));
        }
        self.default_source = Some(id.to_string());
        Ok(())
    }

    fn register_contents(
        &mut self,
        contents: Box<dyn ContentsService>,
    ) -> Result<(), NotebookRuntimeError> {
        let id = contents.id().to_string();
        let contents: Rc<dyn ContentsService> = Rc::from(contents);
        self.contents.retain(|(existing, _)| existing != &id);
        self.contents.push((id, contents));
        Ok(())
    }

    fn unregister_contents(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        let before = self.contents.len();
        self.contents.retain(|(existing, _)| existing != id);
        if self.contents.len() == before {
            return Err(NotebookRuntimeError::Contents(ContentsError::NotFound(
                id.to_string(),
            )));
        }
        if self.default_contents.as_deref() == Some(id) {
            self.default_contents = None;
        }
        Ok(())
    }

    fn list_contents(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self
            .contents
            .iter()
            .map(|(_, contents)| contents.descriptor())
            .collect())
    }

    fn set_default_contents(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.find_contents(id).is_none() {
            return Err(NotebookRuntimeError::Contents(ContentsError::NotFound(
                id.to_string(),
            )));
        }
        self.default_contents = Some(id.to_string());
        Ok(())
    }

    fn register_kernel(
        &mut self,
        kernel: Box<dyn KernelDispatcher>,
    ) -> Result<(), NotebookRuntimeError> {
        let id = kernel.id().to_string();
        let kernel: Rc<dyn KernelDispatcher> = Rc::from(kernel);
        self.kernels.retain(|(existing, _)| existing != &id);
        self.kernels.push((id, kernel));
        Ok(())
    }

    fn unregister_kernel(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        let before = self.kernels.len();
        self.kernels.retain(|(existing, _)| existing != id);
        if self.kernels.len() == before {
            return Err(NotebookRuntimeError::Dispatcher(
                KernelDispatcherError::NotFound(id.to_string()),
            ));
        }
        if self.default_kernel.as_deref() == Some(id) {
            self.default_kernel = None;
        }
        Ok(())
    }

    fn list_kernels(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self
            .kernels
            .iter()
            .map(|(_, kernel)| kernel.descriptor())
            .collect())
    }

    fn set_default_kernel(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.find_kernel(id).is_none() {
            return Err(NotebookRuntimeError::Dispatcher(
                KernelDispatcherError::NotFound(id.to_string()),
            ));
        }
        self.default_kernel = Some(id.to_string());
        Ok(())
    }
}
