//! `ContentsRegistry` (ADR 0011 amendment 19): the DEFAULT searchable contents
//! registry — the `ContentsService` router. An insertion-ordered
//! `Vec<(id, Rc<dyn ContentsService>)>` plus a default, and a FALLBACK to the
//! shared `SourceRegistry`: `retrieve` picks a contents service (ordered
//! `contents` hints, then the `content` hint, then scheme, then default),
//! tries its `retrieve`, and on `NotFound`/`UnsupportedReference` falls back
//! to the source registry (sources own the cells). `save`/`delete` route to
//! the picked contents; `list` fans out over all registered contents.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::EntityMap;

use crate::adapters::hints::{stamp_hints, str_vec};
use crate::adapters::keys::{DESC_SCHEMES, REF_CONTENT, REF_CONTENTS, REF_SCHEME};
use crate::adapters::sources::registry::SourceRegistry;
use crate::domain::SourceService;
use crate::domain::nbformat::{DYNRT_CONTENT, set_dynrt};
use crate::domain::{ContentsError, ContentsService};

/// The default searchable contents registry (router with source fallback).
pub struct ContentsRegistry {
    contents: RefCell<Vec<(String, Rc<dyn ContentsService>)>>,
    default: RefCell<Option<String>>,
    fallback: RefCell<Rc<SourceRegistry>>,
}

impl ContentsRegistry {
    pub fn new(fallback: Rc<SourceRegistry>) -> Self {
        ContentsRegistry {
            contents: RefCell::new(Vec::new()),
            default: RefCell::new(None),
            fallback: RefCell::new(fallback),
        }
    }

    /// A registry with one contents service, registered and set as default.
    pub fn with(contents: Rc<dyn ContentsService>, fallback: Rc<SourceRegistry>) -> Self {
        let registry = Self::new(fallback);
        registry.register_default(contents);
        registry
    }

    /// Replace the source-registry fallback (e.g. after `set_source`).
    pub fn set_fallback(&self, fallback: Rc<SourceRegistry>) {
        *self.fallback.borrow_mut() = fallback;
    }

    /// Register `contents` under its `id()` and make it the default.
    pub fn register_default(&self, contents: Rc<dyn ContentsService>) {
        let id = contents.id().to_string();
        self.register(contents);
        *self.default.borrow_mut() = Some(id);
    }

    /// Register `contents` under its `id()` (re-registering replaces in place).
    pub fn register(&self, contents: Rc<dyn ContentsService>) {
        let id = contents.id().to_string();
        let mut contents_list = self.contents.borrow_mut();
        contents_list.retain(|(existing, _)| existing != &id);
        contents_list.push((id, contents));
    }

    /// Register a boxed contents service.
    pub fn register_boxed(&self, contents: Box<dyn ContentsService>) {
        self.register(Rc::from(contents));
    }

    /// Remove the contents service registered under `id`.
    pub fn unregister(&self, id: &str) -> bool {
        let mut contents = self.contents.borrow_mut();
        let before = contents.len();
        contents.retain(|(existing, _)| existing != id);
        let removed = contents.len() != before;
        if removed && self.default.borrow().as_deref() == Some(id) {
            *self.default.borrow_mut() = None;
        }
        removed
    }

    /// Descriptors of all registered contents services (registration order).
    pub fn list(&self) -> Vec<EntityMap> {
        self.contents
            .borrow()
            .iter()
            .map(|(_, contents)| contents.descriptor())
            .collect()
    }

    /// Set the default contents service. Errors when `id` is not registered.
    pub fn set_default(&self, id: &str) -> Result<(), ContentsError> {
        if !self
            .contents
            .borrow()
            .iter()
            .any(|(existing, _)| existing == id)
        {
            return Err(ContentsError::NotFound(id.to_string()));
        }
        *self.default.borrow_mut() = Some(id.to_string());
        Ok(())
    }

    /// Pick the contents service for `reference`: ordered `contents` id
    /// hints, then the single `content` hint, then scheme, then default.
    /// `None` = no contents service claims it (caller falls back to sources).
    pub fn pick(&self, reference: &EntityMap) -> Option<(String, usize)> {
        let contents = self.contents.borrow();
        // 1. ordered contents-id hints
        for hint in str_vec(reference.get(REF_CONTENTS)) {
            if let Some((idx, _)) = contents.iter().enumerate().find(|(_, (id, _))| id == &hint) {
                return Some((hint, idx));
            }
        }
        // 2. single content hint
        if let Some(hint) = reference.get_str(REF_CONTENT) {
            if let Some((idx, _)) = contents.iter().enumerate().find(|(_, (id, _))| id == hint) {
                return Some((hint.to_string(), idx));
            }
        }
        // 3. scheme match against each contents service's descriptor schemes
        let scheme = reference.get_str(REF_SCHEME).unwrap_or("");
        if !scheme.is_empty() {
            for (idx, (_, service)) in contents.iter().enumerate() {
                if str_vec(service.descriptor().get(DESC_SCHEMES))
                    .iter()
                    .any(|s| s.as_str() == scheme)
                {
                    return Some((contents[idx].0.clone(), idx));
                }
            }
        }
        // 4. default
        if let Some(default) = &*self.default.borrow() {
            if let Some((idx, _)) = contents
                .iter()
                .enumerate()
                .find(|(_, (id, _))| id == default)
            {
                return Some((default.clone(), idx));
            }
        }
        None
    }
}

#[async_trait(?Send)]
impl ContentsService for ContentsRegistry {
    fn id(&self) -> &str {
        "contents-registry"
    }

    /// Curated lookup first (registered contents services, by hints/scheme/
    /// default), falling back to the source registry — a contents service
    /// curates references and proxies the fetch to the source that owns the
    /// cell (remote or local, mixed).
    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, ContentsError> {
        if let Some((id, idx)) = self.pick(reference) {
            // clone the Rc out so no RefCell borrow is held across the await
            let service = self.contents.borrow()[idx].1.clone();
            match service.retrieve(reference).await {
                Ok(mut cell) => {
                    stamp_hints(&mut cell, reference);
                    set_dynrt(&mut cell, DYNRT_CONTENT, dyn_rt_reflect::box_reflect(id));
                    return Ok(cell);
                }
                // no curated entry — fall through to the sources
                Err(ContentsError::NotFound(_)) | Err(ContentsError::UnsupportedReference(_)) => {}
                Err(err) => return Err(err),
            }
        }
        let fallback = self.fallback.borrow().clone();
        let cell = SourceService::retrieve(&*fallback, reference).await?;
        Ok(cell)
    }

    async fn save(&self, reference: &EntityMap, content: &EntityMap) -> Result<(), ContentsError> {
        let (_, idx) = self
            .pick(reference)
            .ok_or_else(|| ContentsError::NotFound("no contents service registered".to_string()))?;
        let service = self.contents.borrow()[idx].1.clone();
        service.save(reference, content).await
    }

    async fn delete(&self, reference: &EntityMap) -> Result<(), ContentsError> {
        let (_, idx) = self
            .pick(reference)
            .ok_or_else(|| ContentsError::NotFound("no contents service registered".to_string()))?;
        let service = self.contents.borrow()[idx].1.clone();
        service.delete(reference).await
    }

    async fn list(&self) -> Result<Vec<EntityMap>, ContentsError> {
        // fan out to all registered contents services, concatenated
        let all: Vec<Rc<dyn ContentsService>> = self
            .contents
            .borrow()
            .iter()
            .map(|(_, contents)| contents.clone())
            .collect();
        let mut out = Vec::new();
        for contents in all {
            out.extend(contents.list().await?);
        }
        Ok(out)
    }
}
