//! Polyglot routers: `PolyglotLocator` and `PolyglotKernelDispatcher` dispatch
//! to registered sub-ports by `id()`, guided by the routing hint arrays —
//! references carry `locators`/`kernels` hints (copied into the cell as
//! `metadata.dynrt.locators`/`kernels`), cells may hint `metadata.dynrt.kernel`.
//! Hints are preferences, in order: the first hint that names a registered
//! port wins; absent hints fall back to scheme matching against the locators'
//! `descriptor()` `schemes`, then to the default port. The resolved ids are
//! stamped onto the cell (`metadata.dynrt.locator` / `.kernel`) so the choice
//! is introspectable and so `execute` can re-read the resolution from `prepare`.

use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_notebook_runtime::adapters::keys::{DESC_SCHEMES, REF_LOCATORS, REF_SCHEME};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_METADATA, DYNRT_KERNEL, DYNRT_KERNELS, DYNRT_LOCATOR, DYNRT_METADATA, kernel_id_of,
    set_dynrt,
};
use dyn_rt_notebook_runtime::domain::{
    Context, EmptyContext, EntityMap, KernelDispatcher, KernelDispatcherError, Locator,
    LocatorError, PreparedCell, box_reflect,
};
use dyn_rt_reflect::Reflect;

/// Extract a `Vec<String>` prop from an entity (hints, schemes, …).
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

/// Remove `key` from the cell's `metadata.dynrt` (used to consume a routing
/// hint before delegating to the chosen sub-dispatcher).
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

/// The schemes a locator declares in its `descriptor()` (`DESC_SCHEMES`).
fn locator_schemes(locator: &dyn Locator) -> Vec<String> {
    str_vec(locator.descriptor().get(DESC_SCHEMES))
}

/// A `Locator` that routes references to registered sub-locators by `id()`,
/// guided by the reference's `locators` hints and `scheme`, then a default.
pub struct PolyglotLocator {
    locators: Vec<(String, Box<dyn Locator>)>,
    default: Option<String>,
}

impl PolyglotLocator {
    pub fn new() -> Self {
        PolyglotLocator {
            locators: Vec::new(),
            default: None,
        }
    }

    pub fn register<L: Locator + 'static>(mut self, locator: L) -> Self {
        let id = locator.id().to_string();
        self.locators.push((id, Box::new(locator)));
        self
    }

    pub fn with_default(mut self, id: &str) -> Self {
        self.default = Some(id.to_string());
        self
    }

    fn pick(&self, reference: &EntityMap) -> Result<(&dyn Locator, String), LocatorError> {
        // 1. ordered locator hints
        for hint in str_vec(reference.get(REF_LOCATORS)) {
            if let Some((_, locator)) = self.locators.iter().find(|(id, _)| *id == hint) {
                return Ok((&**locator, hint));
            }
        }
        // 2. scheme match against each locator's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (id, locator) in &self.locators {
                if locator_schemes(&**locator).iter().any(|s| s == scheme) {
                    return Ok((&**locator, id.clone()));
                }
            }
        }
        // 3. default
        if let Some(default) = &self.default {
            if let Some((_, locator)) = self.locators.iter().find(|(id, _)| id == default) {
                return Ok((&**locator, default.clone()));
            }
        }
        Err(LocatorError::UnsupportedReference(format!(
            "no locator for reference (scheme {scheme:?}, hints {:?})",
            str_vec(reference.get(REF_LOCATORS))
        )))
    }
}

impl Default for PolyglotLocator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl Locator for PolyglotLocator {
    fn id(&self) -> &str {
        "polyglot"
    }

    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let (locator, id) = self.pick(reference)?;
        let mut cell = locator.locate(reference).await?;
        // record the resolved locator on the cell
        set_dynrt(&mut cell, DYNRT_LOCATOR, box_reflect(id));
        Ok(cell)
    }
}

/// A `KernelDispatcher` that routes cells to registered sub-dispatchers by
/// `id()`, guided by the cell's `metadata.dynrt.kernels` hints, then the
/// `metadata.dynrt.kernel` hint, then a default. `prepare` consumes the
/// routing hint, delegates to the chosen dispatcher, and stamps the RESOLVED
/// registration id at `metadata.dynrt.kernel` itself (a sub-dispatcher may be
/// registered under an alias, so the router's stamp is authoritative);
/// `execute` reads that resolution and delegates.
pub struct PolyglotKernelDispatcher {
    dispatchers: Vec<(String, Rc<dyn KernelDispatcher>)>,
    default: Option<String>,
}

impl PolyglotKernelDispatcher {
    pub fn new() -> Self {
        PolyglotKernelDispatcher {
            dispatchers: Vec::new(),
            default: None,
        }
    }

    pub fn register<D: KernelDispatcher + 'static>(mut self, dispatcher: D) -> Self {
        let id = dispatcher.id().to_string();
        self.dispatchers.push((id, Rc::new(dispatcher)));
        self
    }

    pub fn register_shared(mut self, id: &str, dispatcher: Rc<dyn KernelDispatcher>) -> Self {
        self.dispatchers.push((id.to_string(), dispatcher));
        self
    }

    pub fn with_default(mut self, id: &str) -> Self {
        self.default = Some(id.to_string());
        self
    }

    fn find(&self, id: &str) -> Option<Rc<dyn KernelDispatcher>> {
        self.dispatchers
            .iter()
            .find(|(registered, _)| registered == id)
            .map(|(_, dispatcher)| dispatcher.clone())
    }

    /// Pick the sub-dispatcher for `cell`: returns the REGISTRATION id + the
    /// dispatcher. Hints: ordered `metadata.dynrt.kernels` array (unknown
    /// entries skipped — hints are preferences), then the
    /// `metadata.dynrt.kernel` hint (unknown = explicit NotFound), then default.
    fn pick(
        &self,
        cell: &EntityMap,
    ) -> Result<(String, Rc<dyn KernelDispatcher>), KernelDispatcherError> {
        let dynrt = dynrt_of(cell);
        // 1. ordered kernel hints on the cell
        if let Some(dynrt) = &dynrt {
            for hint in str_vec(dynrt.get(DYNRT_KERNELS)) {
                if let Some(dispatcher) = self.find(hint.as_str()) {
                    return Ok((hint, dispatcher));
                }
            }
        }
        // 2. the kernel hint (metadata.dynrt.kernel) — a caller-provided routing hint
        if let Some(hint) = kernel_id_of(cell) {
            if let Some(dispatcher) = self.find(hint) {
                return Ok((hint.to_string(), dispatcher));
            }
            // a hint naming an UNREGISTERED kernel is an explicit resolution failure
            return Err(KernelDispatcherError::NotFound(format!(
                "cell requests kernel {hint:?}; not in this polyglot dispatcher"
            )));
        }
        // 3. default
        if let Some(default) = &self.default {
            if let Some(dispatcher) = self.find(default) {
                return Ok((default.clone(), dispatcher));
            }
        }
        Err(KernelDispatcherError::NotFound(
            "no kernel for cell (no hints, no default)".to_string(),
        ))
    }
}

impl Default for PolyglotKernelDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl KernelDispatcher for PolyglotKernelDispatcher {
    fn id(&self) -> &str {
        "polyglot"
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        // delegate to the default dispatcher's ambient context
        match &self.default {
            Some(default) => match self.find(default) {
                Some(dispatcher) => dispatcher.context().await,
                None => Ok(Box::new(EmptyContext)),
            },
            None => Ok(Box::new(EmptyContext)),
        }
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        let (id, dispatcher) = self.pick(cell)?;
        // the router consumed the routing hint — delegate without it, then
        // stamp the RESOLVED registration id itself (the sub-dispatcher may be
        // registered under an alias, so its own stamp is not authoritative here)
        let mut routed = cell.clone();
        remove_dynrt(&mut routed, DYNRT_KERNEL);
        let mut prepared = dispatcher.prepare(&routed).await?;
        set_dynrt(&mut prepared.cell, DYNRT_KERNEL, box_reflect(id));
        Ok(prepared)
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        // execute reads the RESOLVED kernel from the cell (stamped by prepare)
        self.resolved_dispatcher(cell)?.execute(cell, ctx).await
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        // delegate streaming to the resolved sub-dispatcher so its
        // execute_events override (e.g. the fn kernel's) is honored
        self.resolved_dispatcher(cell)?
            .execute_events(cell, ctx, sink)
            .await
    }
}

impl PolyglotKernelDispatcher {
    /// The sub-dispatcher for `cell`, read from the RESOLVED
    /// `metadata.dynrt.kernel` stamped by `prepare`.
    fn resolved_dispatcher(
        &self,
        cell: &EntityMap,
    ) -> Result<Rc<dyn KernelDispatcher>, KernelDispatcherError> {
        let resolved = kernel_id_of(cell).ok_or_else(|| {
            KernelDispatcherError::NotFound(
                "cell has no resolved metadata.dynrt.kernel; prepare first".to_string(),
            )
        })?;
        self.find(resolved).ok_or_else(|| {
            KernelDispatcherError::NotFound(format!(
                "resolved kernel {resolved:?} not in this polyglot dispatcher"
            ))
        })
    }
}
