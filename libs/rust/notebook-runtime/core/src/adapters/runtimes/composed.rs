//! `ComposedNotebookRuntime` (ADR 0011, amendment 11): the DEFAULT runtime —
//! pure coordination (`locate → dispatch → execute/report`) over REGISTRIES
//! of locators and kernels that it owns. It implements `Locator` and
//! `KernelDispatcher` itself, routing by the extended-nbformat hints, and
//! exposes all three port references; `NotebookRuntime::locator()` /
//! `dispatcher()` return the runtime itself, so `run` = locate (routed) +
//! execute (routed).
//!
//! Routing hints (reference → cell via `metadata.dynrt.*`, array order =
//! importance): ordered id hints `locators` / `kernels`, then `scheme`
//! (locators' `descriptor().schemes`), then `language` (descriptor
//! `languages`), then ordered `tags` (descriptor `tags`), then ordered
//! `capabilities` (descriptor `capabilities`), then the default port. The
//! resolved ids are stamped back into the cell (`metadata.dynrt.locator` /
//! `.kernel`) so `execute` re-reads the resolution from `prepare`.
//!
//! The registry-like `NotebookRuntime::register_*` / `unregister_*` /
//! `list_*` / `set_default_*` methods are implemented here (the port's
//! default bodies are `NotImplemented`). `new()` starts empty; `with(locator,
//! dispatcher)` registers one of each and makes them the defaults.
//! `set_cell_executor` swaps in a custom executor (caching, metering,
//! DAG-driving, …) without touching the registries.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect};

use crate::adapters::keys::{
    DESC_CAPABILITIES, DESC_LANGUAGES, DESC_SCHEMES, DESC_TAGS, REF_CAPABILITIES, REF_KERNELS,
    REF_LANGUAGE, REF_LOCATORS, REF_SCHEME, REF_TAGS,
};
use crate::domain::nbformat::{
    CELL_METADATA, DYNRT_CAPABILITIES, DYNRT_KERNEL, DYNRT_KERNELS, DYNRT_LANGUAGE, DYNRT_LOCATOR,
    DYNRT_LOCATORS, DYNRT_METADATA, DYNRT_TAGS, kernel_id_of, set_dynrt,
};
use crate::domain::ports::channel::EventSink;
use crate::domain::{
    Context, EmptyContext, KernelDispatcher, KernelDispatcherError, Locator, LocatorError,
    NotebookCellExecutor, NotebookRuntime, NotebookRuntimeError, PreparedCell,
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
        (REF_LOCATORS, DYNRT_LOCATORS),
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

/// The default runtime: registries of locators and kernels + coordination.
pub struct ComposedNotebookRuntime {
    locators: Vec<(String, Box<dyn Locator>)>,
    default_locator: Option<String>,
    kernels: Vec<(String, Rc<dyn KernelDispatcher>)>,
    default_kernel: Option<String>,
    custom_executor: Option<Box<dyn NotebookCellExecutor>>,
}

impl ComposedNotebookRuntime {
    /// An empty runtime — register locators/kernels via the port methods.
    pub fn new() -> Self {
        ComposedNotebookRuntime {
            locators: Vec::new(),
            default_locator: None,
            kernels: Vec::new(),
            default_kernel: None,
            custom_executor: None,
        }
    }

    /// Register one locator + one kernel and make them the defaults.
    pub fn with<L: Locator + 'static, D: KernelDispatcher + 'static>(
        locator: L,
        dispatcher: D,
    ) -> Self {
        let mut runtime = Self::new();
        let locator_id = locator.id().to_string();
        let kernel_id = dispatcher.id().to_string();
        runtime.default_locator = Some(locator_id.clone());
        runtime.locators.push((locator_id, Box::new(locator)));
        runtime.default_kernel = Some(kernel_id.clone());
        runtime.kernels.push((kernel_id, Rc::new(dispatcher)));
        runtime
    }

    fn find_locator(&self, id: &str) -> Option<&dyn Locator> {
        self.locators
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, locator)| &**locator as &dyn Locator)
    }

    fn find_kernel(&self, id: &str) -> Option<Rc<dyn KernelDispatcher>> {
        self.kernels
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, kernel)| kernel.clone())
    }

    /// Pick the locator for `reference`: ordered id hints, then scheme, then
    /// language, then ordered tags, then ordered capabilities, then default.
    fn pick_locator(&self, reference: &EntityMap) -> Result<(&dyn Locator, String), LocatorError> {
        // 1. ordered locator-id hints
        for hint in str_vec(reference.get(REF_LOCATORS)) {
            if let Some(locator) = self.find_locator(&hint) {
                return Ok((locator, hint));
            }
        }
        // 2. scheme match against each locator's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (id, locator) in &self.locators {
                if str_vec(locator.descriptor().get(DESC_SCHEMES))
                    .iter()
                    .any(|s| s.as_str() == scheme)
                {
                    return Ok((&**locator, id.clone()));
                }
            }
        }
        // 3. language match against descriptor languages
        if let Some(language) = reference.get_str(REF_LANGUAGE) {
            for (id, locator) in &self.locators {
                if str_vec(locator.descriptor().get(DESC_LANGUAGES))
                    .iter()
                    .any(|l| l.as_str() == language)
                {
                    return Ok((&**locator, id.clone()));
                }
            }
        }
        // 4. ordered tag hints against descriptor tags (order = importance)
        for tag in str_vec(reference.get(REF_TAGS)) {
            for (id, locator) in &self.locators {
                if str_vec(locator.descriptor().get(DESC_TAGS))
                    .iter()
                    .any(|t| t.as_str() == tag)
                {
                    return Ok((&**locator, id.clone()));
                }
            }
        }
        // 5. ordered capability hints against descriptor capabilities
        for cap in str_vec(reference.get(REF_CAPABILITIES)) {
            for (id, locator) in &self.locators {
                if str_vec(locator.descriptor().get(DESC_CAPABILITIES))
                    .iter()
                    .any(|c| c.as_str() == cap)
                {
                    return Ok((&**locator, id.clone()));
                }
            }
        }
        // 6. default
        if let Some(default) = &self.default_locator {
            if let Some(locator) = self.find_locator(default) {
                return Ok((locator, default.clone()));
            }
        }
        Err(LocatorError::UnsupportedReference(format!(
            "no locator for reference (scheme {scheme:?}, hints {:?})",
            str_vec(reference.get(REF_LOCATORS))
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
impl Locator for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let (locator, id) = self.pick_locator(reference)?;
        let mut cell = locator.locate(reference).await?;
        stamp_hints(&mut cell, reference);
        set_dynrt(&mut cell, DYNRT_LOCATOR, box_reflect(id));
        Ok(cell)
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

    fn locator(&self) -> &dyn Locator {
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

    fn set_locator(&mut self, locator: Box<dyn Locator>) {
        // register (override same id) + make default
        let id = locator.id().to_string();
        self.locators.retain(|(existing, _)| existing != &id);
        self.locators.push((id.clone(), locator));
        self.default_locator = Some(id);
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

    fn register_locator(&mut self, locator: Box<dyn Locator>) -> Result<(), NotebookRuntimeError> {
        let id = locator.id().to_string();
        self.locators.retain(|(existing, _)| existing != &id);
        self.locators.push((id, locator));
        Ok(())
    }

    fn unregister_locator(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        let before = self.locators.len();
        self.locators.retain(|(existing, _)| existing != id);
        if self.locators.len() == before {
            return Err(NotebookRuntimeError::Locator(LocatorError::NotFound(
                id.to_string(),
            )));
        }
        if self.default_locator.as_deref() == Some(id) {
            self.default_locator = None;
        }
        Ok(())
    }

    fn list_locators(&self) -> Result<Vec<EntityMap>, NotebookRuntimeError> {
        Ok(self
            .locators
            .iter()
            .map(|(_, locator)| locator.descriptor())
            .collect())
    }

    fn set_default_locator(&mut self, id: &str) -> Result<(), NotebookRuntimeError> {
        if self.find_locator(id).is_none() {
            return Err(NotebookRuntimeError::Locator(LocatorError::NotFound(
                id.to_string(),
            )));
        }
        self.default_locator = Some(id.to_string());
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
