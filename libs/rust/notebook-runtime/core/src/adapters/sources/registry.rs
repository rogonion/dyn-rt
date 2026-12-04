//! `SourceRegistry` (ADR 0011 amendment 19): the DEFAULT searchable source
//! registry — an insertion-ordered `Vec<(id, Rc<dyn SourceService>)>` (a
//! `HashMap<String, Rc<dyn SourceService>>` would lose registration order)
//! plus a default, with the routing `pick` logic: ordered `sources` id hints,
//! then `scheme` (descriptor `schemes`), then `language`, then ordered `tags`,
//! then ordered `capabilities`, then the default. It implements
//! `SourceService` itself as the router, so `DynRtNotebookRuntime::source()`
//! returns it directly. Registration is a `&self` operation (interior
//! mutability) so the contents registry's fallback can share the same `Rc`.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::adapters::hints::{stamp_hints, str_vec};
use crate::adapters::keys::{
    DESC_CAPABILITIES, DESC_LANGUAGES, DESC_SCHEMES, DESC_TAGS, REF_CAPABILITIES, REF_LANGUAGE,
    REF_SCHEME, REF_SOURCES, REF_TAGS,
};
use crate::domain::nbformat::{DYNRT_SOURCE, set_dynrt};
use crate::domain::{SourceError, SourceService};

/// The default searchable source registry (router).
pub struct SourceRegistry {
    sources: RefCell<Vec<(String, Rc<dyn SourceService>)>>,
    default: RefCell<Option<String>>,
}

impl SourceRegistry {
    pub fn new() -> Self {
        SourceRegistry {
            sources: RefCell::new(Vec::new()),
            default: RefCell::new(None),
        }
    }

    /// A registry with one shared (`Rc`) source, registered and set as the default.
    pub fn with(source: Rc<dyn SourceService>) -> Self {
        let registry = Self::new();
        registry.register_default(source);
        registry
    }

    /// Register a shared (`Rc`) source under its `id()` (re-registering
    /// replaces in place, keeping the position) and make it the default.
    /// Clone the `Rc` to keep a handle to the source after registering.
    pub fn register_default(&self, source: Rc<dyn SourceService>) {
        let id = source.id().to_string();
        self.register(source);
        *self.default.borrow_mut() = Some(id);
    }

    /// Register a shared (`Rc`) source under its `id()` (re-registering
    /// replaces in place). Like the kernel/contents registries, registration
    /// takes `Rc` so one instance can be shared across registries and kept as
    /// a handle by the caller.
    pub fn register(&self, source: Rc<dyn SourceService>) {
        let id = source.id().to_string();
        let mut sources = self.sources.borrow_mut();
        sources.retain(|(existing, _)| existing != &id);
        sources.push((id, source));
    }

    /// Register an owned (`Box`) source under its `id()`.
    pub fn register_boxed(&self, source: Box<dyn SourceService>) {
        self.register(Rc::from(source));
    }

    /// Remove the source registered under `id`. Returns whether it was there.
    pub fn unregister(&self, id: &str) -> bool {
        let mut sources = self.sources.borrow_mut();
        let before = sources.len();
        sources.retain(|(existing, _)| existing != id);
        let removed = sources.len() != before;
        if removed && self.default.borrow().as_deref() == Some(id) {
            *self.default.borrow_mut() = None;
        }
        removed
    }

    /// Descriptors of all registered sources (registration order).
    pub fn list(&self) -> Vec<EntityMap> {
        self.sources
            .borrow()
            .iter()
            .map(|(_, source)| source.descriptor())
            .collect()
    }

    /// Set the default source. Errors when `id` is not registered.
    pub fn set_default(&self, id: &str) -> Result<(), SourceError> {
        if !self
            .sources
            .borrow()
            .iter()
            .any(|(existing, _)| existing == id)
        {
            return Err(SourceError::NotFound(id.to_string()));
        }
        *self.default.borrow_mut() = Some(id.to_string());
        Ok(())
    }

    /// Pick the source for `reference`: ordered id hints, then scheme, then
    /// language, then ordered tags, then ordered capabilities, then default.
    /// Returns `(resolved id, index)`; `retrieve_with` runs the picked one.
    pub fn pick(&self, reference: &EntityMap) -> Result<(String, usize), SourceError> {
        let sources = self.sources.borrow();
        // 1. ordered source-id hints
        for hint in str_vec(reference.get(REF_SOURCES)) {
            if let Some((idx, _)) = sources.iter().enumerate().find(|(_, (id, _))| id == &hint) {
                return Ok((hint, idx));
            }
        }
        // 2. scheme match against each source's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (idx, (_, source)) in sources.iter().enumerate() {
                if str_vec(source.descriptor().get(DESC_SCHEMES))
                    .iter()
                    .any(|s| s.as_str() == scheme)
                {
                    return Ok((sources[idx].0.clone(), idx));
                }
            }
        }
        // 3. language match against descriptor languages
        if let Some(language) = reference.get_str(REF_LANGUAGE) {
            for (idx, (_, source)) in sources.iter().enumerate() {
                if str_vec(source.descriptor().get(DESC_LANGUAGES))
                    .iter()
                    .any(|l| l.as_str() == language)
                {
                    return Ok((sources[idx].0.clone(), idx));
                }
            }
        }
        // 4. ordered tag hints against descriptor tags (order = importance)
        for tag in str_vec(reference.get(REF_TAGS)) {
            for (idx, (_, source)) in sources.iter().enumerate() {
                if str_vec(source.descriptor().get(DESC_TAGS))
                    .iter()
                    .any(|t| t.as_str() == tag)
                {
                    return Ok((sources[idx].0.clone(), idx));
                }
            }
        }
        // 5. ordered capability hints against descriptor capabilities
        for cap in str_vec(reference.get(REF_CAPABILITIES)) {
            for (idx, (_, source)) in sources.iter().enumerate() {
                if str_vec(source.descriptor().get(DESC_CAPABILITIES))
                    .iter()
                    .any(|c| c.as_str() == cap)
                {
                    return Ok((sources[idx].0.clone(), idx));
                }
            }
        }
        // 6. default
        if let Some(default) = &*self.default.borrow() {
            if let Some((idx, _)) = sources
                .iter()
                .enumerate()
                .find(|(_, (id, _))| id == default)
            {
                return Ok((default.clone(), idx));
            }
        }
        Err(SourceError::UnsupportedReference(format!(
            "no source for reference (scheme {scheme:?}, hints {:?})",
            str_vec(reference.get(REF_SOURCES))
        )))
    }
}

impl Default for SourceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl SourceService for SourceRegistry {
    fn id(&self) -> &str {
        "source-registry"
    }

    /// Route: pick the source for the reference, delegate `retrieve`, stamp
    /// the hints + the resolved source id into the cell.
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let (id, idx) = self.pick(reference)?;
        // clone the Rc out so no RefCell borrow is held across the await
        let source = self.sources.borrow()[idx].1.clone();
        let mut cell = source.retrieve(reference).await?;
        stamp_hints(&mut cell, reference);
        set_dynrt(&mut cell, DYNRT_SOURCE, box_reflect(id));
        Ok(cell)
    }
}
