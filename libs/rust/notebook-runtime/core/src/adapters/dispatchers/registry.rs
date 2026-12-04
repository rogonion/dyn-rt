//! `KernelRegistry` (ADR 0011 amendment 19): the DEFAULT searchable kernel
//! registry — the `KernelDispatcher` proxy. An insertion-ordered
//! `Vec<(id, Rc<dyn Kernel>)>` plus a default; `prepare` picks the kernel for
//! the cell (ordered `dynrt.kernels` hints, then the `dynrt.kernel` hint — an
//! UNREGISTERED hint is an explicit `NotFound` — then language, then ordered
//! tags, then the default), delegates to the kernel's own `prepare`, and
//! stamps the RESOLVED id at `metadata.dynrt.kernel`; `execute`/`execute_events`
//! re-read the resolved id from the cell and delegate to that kernel.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::adapters::hints::{dynrt_of, str_vec};
use crate::adapters::keys::{DESC_LANGUAGES, DESC_TAGS};
use crate::domain::nbformat::{
    DYNRT_KERNEL, DYNRT_KERNELS, DYNRT_LANGUAGE, DYNRT_TAGS, kernel_id_of, set_dynrt,
};
use crate::domain::ports::channel::EventSink;
use crate::domain::{
    Context, EmptyContext, Kernel, KernelDispatcher, KernelDispatcherError, PreparedCell,
};

/// The default searchable kernel registry (the dispatcher proxy).
pub struct KernelRegistry {
    kernels: RefCell<Vec<(String, Rc<dyn Kernel>)>>,
    default: RefCell<Option<String>>,
}

impl KernelRegistry {
    pub fn new() -> Self {
        KernelRegistry {
            kernels: RefCell::new(Vec::new()),
            default: RefCell::new(None),
        }
    }

    /// A registry with one kernel, registered and set as the default.
    pub fn with(kernel: Rc<dyn Kernel>) -> Self {
        let registry = Self::new();
        registry.register_default(kernel);
        registry
    }

    /// Register `kernel` under its `id()` and make it the default.
    pub fn register_default(&self, kernel: Rc<dyn Kernel>) {
        let id = kernel.id().to_string();
        self.register(kernel);
        *self.default.borrow_mut() = Some(id);
    }

    /// Register `kernel` under its `id()` (re-registering replaces in place).
    pub fn register(&self, kernel: Rc<dyn Kernel>) {
        let id = kernel.id().to_string();
        let mut kernels = self.kernels.borrow_mut();
        kernels.retain(|(existing, _)| existing != &id);
        kernels.push((id, kernel));
    }

    /// Register a boxed kernel.
    pub fn register_boxed(&self, kernel: Box<dyn Kernel>) {
        self.register(Rc::from(kernel));
    }

    /// Remove the kernel registered under `id`. Returns whether it was there.
    pub fn unregister(&self, id: &str) -> bool {
        let mut kernels = self.kernels.borrow_mut();
        let before = kernels.len();
        kernels.retain(|(existing, _)| existing != id);
        let removed = kernels.len() != before;
        if removed && self.default.borrow().as_deref() == Some(id) {
            *self.default.borrow_mut() = None;
        }
        removed
    }

    /// Descriptors of all registered kernels (registration order).
    pub fn list(&self) -> Vec<EntityMap> {
        self.kernels
            .borrow()
            .iter()
            .map(|(_, kernel)| kernel.descriptor())
            .collect()
    }

    /// Set the default kernel. Errors when `id` is not registered.
    pub fn set_default(&self, id: &str) -> Result<(), KernelDispatcherError> {
        if !self
            .kernels
            .borrow()
            .iter()
            .any(|(existing, _)| existing == id)
        {
            return Err(KernelDispatcherError::NotFound(id.to_string()));
        }
        *self.default.borrow_mut() = Some(id.to_string());
        Ok(())
    }

    /// Pick the kernel for `cell`: ordered `dynrt.kernels` hints, then the
    /// `dynrt.kernel` hint (unregistered = explicit `NotFound`), then
    /// language, then ordered tags, then default. Returns `(resolved id, index)`.
    pub fn pick(&self, cell: &EntityMap) -> Result<(String, usize), KernelDispatcherError> {
        let kernels = self.kernels.borrow();
        let dynrt = dynrt_of(cell);
        // 1. ordered kernel hints on the cell
        if let Some(dynrt) = &dynrt {
            for hint in str_vec(dynrt.get(DYNRT_KERNELS)) {
                if let Some((idx, _)) = kernels.iter().enumerate().find(|(_, (id, _))| id == &hint)
                {
                    return Ok((hint, idx));
                }
            }
        }
        // 2. the kernel hint — a hint naming an UNREGISTERED kernel is an
        // explicit resolution failure
        if let Some(hint) = kernel_id_of(cell) {
            if let Some((idx, _)) = kernels.iter().enumerate().find(|(_, (id, _))| id == hint) {
                return Ok((hint.to_string(), idx));
            }
            return Err(KernelDispatcherError::NotFound(format!(
                "cell requests kernel {hint:?}; not registered in this runtime"
            )));
        }
        // 3. language match against kernel descriptor languages
        if let Some(language) = dynrt.as_ref().and_then(|d| d.get_str(DYNRT_LANGUAGE)) {
            for (idx, (_, kernel)) in kernels.iter().enumerate() {
                if str_vec(kernel.descriptor().get(DESC_LANGUAGES))
                    .iter()
                    .any(|l| l.as_str() == language)
                {
                    return Ok((kernels[idx].0.clone(), idx));
                }
            }
        }
        // 4. ordered tag hints (order = importance)
        if let Some(dynrt) = &dynrt {
            for tag in str_vec(dynrt.get(DYNRT_TAGS)) {
                for (idx, (_, kernel)) in kernels.iter().enumerate() {
                    if str_vec(kernel.descriptor().get(DESC_TAGS))
                        .iter()
                        .any(|t| t.as_str() == tag)
                    {
                        return Ok((kernels[idx].0.clone(), idx));
                    }
                }
            }
        }
        // 5. default
        if let Some(default) = &*self.default.borrow() {
            if let Some((idx, _)) = kernels
                .iter()
                .enumerate()
                .find(|(_, (id, _))| id == default)
            {
                return Ok((default.clone(), idx));
            }
        }
        Err(KernelDispatcherError::NotFound(
            "no kernel for cell (no hints, no default)".to_string(),
        ))
    }
}

impl Default for KernelRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl KernelDispatcher for KernelRegistry {
    fn id(&self) -> &str {
        "kernel-registry"
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        let kernel = {
            let kernels = self.kernels.borrow();
            let default = self.default.borrow().clone();
            default.and_then(|d| {
                kernels
                    .iter()
                    .find(|(id, _)| id == &d)
                    .map(|(_, k)| k.clone())
            })
        };
        match kernel {
            Some(kernel) => Ok(kernel.context().await?),
            None => Ok(Box::new(EmptyContext)),
        }
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        let (id, idx) = self.pick(cell)?;
        // clone the Rc out so no RefCell borrow is held across the await
        let kernel = self.kernels.borrow()[idx].1.clone();
        // the registry consumed the routing hint — delegate without it, then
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
        let kernel = self.find_resolved(cell)?;
        Ok(kernel.execute(cell, ctx).await?)
    }

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let kernel = self.find_resolved(cell)?;
        Ok(kernel.execute_events(cell, ctx, sink).await?)
    }
}

impl KernelRegistry {
    /// The kernel the cell's resolved `metadata.dynrt.kernel` names (cloned
    /// out of the registry so no borrow is held across the await).
    fn find_resolved(&self, cell: &EntityMap) -> Result<Rc<dyn Kernel>, KernelDispatcherError> {
        let resolved = kernel_id_of(cell).ok_or_else(|| {
            KernelDispatcherError::NotFound(
                "cell has no resolved metadata.dynrt.kernel; prepare first".to_string(),
            )
        })?;
        let kernels = self.kernels.borrow();
        kernels
            .iter()
            .find(|(id, _)| id == resolved)
            .map(|(_, kernel)| kernel.clone())
            .ok_or_else(|| {
                KernelDispatcherError::NotFound(format!(
                    "resolved kernel {resolved:?} not registered in this runtime"
                ))
            })
    }
}

/// Remove `key` from the cell's `metadata.dynrt` (consume a routing hint
/// before delegating).
fn remove_dynrt(cell: &mut EntityMap, key: &str) {
    use crate::domain::nbformat::{CELL_METADATA, DYNRT_METADATA};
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
