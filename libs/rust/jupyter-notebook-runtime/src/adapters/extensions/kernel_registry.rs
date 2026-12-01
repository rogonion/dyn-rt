//! The kernel-registry extension adapters (ADR 0018): `InMemoryKernelRegistry`
//! — the default `KernelRegistryProvider` (registration order preserved,
//! enable/disable per spec) — and `KernelRegistryExtension`, the
//! `ServerExtension` that maps the vendor `dynrt.*_kernel_*` frames onto a
//! provider. A server adapter registers the extension and calls
//! `application::extensions::dispatch_extension` before forwarding frames to
//! a kernel; nothing in the base protocol changes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{EntityMap, box_reflect};

use crate::application::extensions::{spec_from_entity, spec_to_entity};
use crate::domain::extensions::{
    KernelRegistryError, KernelRegistryProvider, ServerExtension, ServerExtensionError,
};
use crate::domain::models::{ExecutionContext, KernelSpec};
use crate::domain::wire::{
    CONTENT_STATUS, DYNRT_ENABLED, DYNRT_KERNEL, DYNRT_KERNELS, DYNRT_SPEC, JupyterChannel,
    JupyterMessage, MSG_DYNRT_LIST_KERNELS_REPLY, MSG_DYNRT_LIST_KERNELS_REQUEST,
    MSG_DYNRT_REGISTER_KERNEL_REPLY, MSG_DYNRT_REGISTER_KERNEL_REQUEST,
    MSG_DYNRT_REMOVE_KERNEL_REPLY, MSG_DYNRT_REMOVE_KERNEL_REQUEST,
    MSG_DYNRT_SET_KERNEL_ENABLED_REPLY, MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST, reply,
};

struct RegistryEntry {
    spec: KernelSpec,
    enabled: bool,
}

/// The default in-memory kernel registry: insertion-ordered specs with an
/// enabled flag each. Cheap, single-threaded (`?Send` world), and directly
/// usable as a `KernelProvisioner`'s spec source.
pub struct InMemoryKernelRegistry {
    entries: RefCell<HashMap<String, RegistryEntry>>,
    order: RefCell<Vec<String>>,
}

impl Default for InMemoryKernelRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryKernelRegistry {
    pub fn new() -> Self {
        InMemoryKernelRegistry {
            entries: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
        }
    }

    /// Register a spec up front (enabled by default).
    pub fn with_spec(self, spec: KernelSpec) -> Self {
        if !self.entries.borrow().contains_key(&spec.name) {
            self.order.borrow_mut().push(spec.name.clone());
        }
        self.entries.borrow_mut().insert(
            spec.name.clone(),
            RegistryEntry {
                spec,
                enabled: true,
            },
        );
        self
    }
}

#[async_trait(?Send)]
impl KernelRegistryProvider for InMemoryKernelRegistry {
    async fn list(&self) -> Result<Vec<KernelSpec>, KernelRegistryError> {
        let order = self.order.borrow();
        let entries = self.entries.borrow();
        Ok(order
            .iter()
            .filter_map(|name| entries.get(name).map(|entry| entry.spec.clone()))
            .collect())
    }

    async fn register(&self, spec: KernelSpec, replace: bool) -> Result<(), KernelRegistryError> {
        let mut entries = self.entries.borrow_mut();
        if entries.contains_key(&spec.name) && !replace {
            return Err(KernelRegistryError::KernelExists(spec.name));
        }
        if !entries.contains_key(&spec.name) {
            self.order.borrow_mut().push(spec.name.clone());
        }
        entries.insert(
            spec.name.clone(),
            RegistryEntry {
                spec,
                enabled: true,
            },
        );
        Ok(())
    }

    async fn remove(&self, name: &str) -> Result<(), KernelRegistryError> {
        let mut entries = self.entries.borrow_mut();
        if entries.remove(name).is_none() {
            return Err(KernelRegistryError::KernelNotFound(name.to_string()));
        }
        self.order.borrow_mut().retain(|n| n != name);
        Ok(())
    }

    async fn set_enabled(&self, name: &str, enabled: bool) -> Result<(), KernelRegistryError> {
        let mut entries = self.entries.borrow_mut();
        match entries.get_mut(name) {
            Some(entry) => {
                entry.enabled = enabled;
                Ok(())
            }
            None => Err(KernelRegistryError::KernelNotFound(name.to_string())),
        }
    }

    async fn is_enabled(&self, name: &str) -> Result<bool, KernelRegistryError> {
        match self.entries.borrow().get(name) {
            Some(entry) => Ok(entry.enabled),
            None => Err(KernelRegistryError::KernelNotFound(name.to_string())),
        }
    }
}

/// The `ServerExtension` bridge: answers the vendor `dynrt.*_kernel_*` frames
/// from a `KernelRegistryProvider`. Wire shape per op:
/// - `dynrt.list_kernels_request` → reply `{status, kernels: [spec entities]}`
/// - `dynrt.register_kernel_request {spec, replace?}` → reply `{status, kernel}`
/// - `dynrt.remove_kernel_request {kernel}` → reply `{status, kernel}`
/// - `dynrt.set_kernel_enabled_request {kernel, enabled}` → reply `{status, kernel, enabled}`
pub struct KernelRegistryExtension {
    pub provider: Rc<dyn KernelRegistryProvider>,
}

impl KernelRegistryExtension {
    pub fn new(provider: Rc<dyn KernelRegistryProvider>) -> Self {
        KernelRegistryExtension { provider }
    }
}

fn ok_reply(msg: &JupyterMessage, reply_type: &str, mut content: EntityMap) -> JupyterMessage {
    content.insert(CONTENT_STATUS, box_reflect("ok".to_string()));
    reply(msg, JupyterChannel::Shell, reply_type, content)
}

fn err_reply(msg: &JupyterMessage, reply_type: &str, error: &str) -> JupyterMessage {
    let mut content = EntityMap::new();
    content.insert(CONTENT_STATUS, box_reflect("error".to_string()));
    content.insert("ename", box_reflect("KernelRegistryError".to_string()));
    content.insert("evalue", box_reflect(error.to_string()));
    reply(msg, JupyterChannel::Shell, reply_type, content)
}

#[async_trait(?Send)]
impl ServerExtension for KernelRegistryExtension {
    fn id(&self) -> &str {
        "dynrt"
    }

    async fn handle(
        &self,
        msg: &JupyterMessage,
        _ctx: &ExecutionContext,
    ) -> Result<Option<JupyterMessage>, ServerExtensionError> {
        match msg.header.msg_type.as_str() {
            MSG_DYNRT_LIST_KERNELS_REQUEST => match self.provider.list().await {
                Ok(specs) => {
                    let mut kernels = Vec::new();
                    for spec in &specs {
                        let enabled = self.provider.is_enabled(&spec.name).await.unwrap_or(false);
                        kernels.push(spec_to_entity(spec, enabled));
                    }
                    let mut content = EntityMap::new();
                    content.insert(DYNRT_KERNELS, box_reflect(kernels));
                    Ok(Some(ok_reply(msg, MSG_DYNRT_LIST_KERNELS_REPLY, content)))
                }
                Err(e) => Ok(Some(err_reply(
                    msg,
                    MSG_DYNRT_LIST_KERNELS_REPLY,
                    &e.to_string(),
                ))),
            },
            MSG_DYNRT_REGISTER_KERNEL_REQUEST => {
                let spec_entity = msg.content.get(DYNRT_SPEC).ok_or_else(|| {
                    ServerExtensionError::NotFound(format!("missing {DYNRT_SPEC} payload"))
                })?;
                let spec_entity = spec_entity
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .ok_or_else(|| {
                        ServerExtensionError::NotFound(format!("{DYNRT_SPEC} is not an entity"))
                    })?;
                let spec = match spec_from_entity(spec_entity) {
                    Ok(spec) => spec,
                    Err(e) => return Ok(Some(err_reply(msg, MSG_DYNRT_REGISTER_KERNEL_REPLY, &e))),
                };
                let replace = msg
                    .content
                    .get("replace")
                    .and_then(|v| v.reflect_scalar_bool())
                    .unwrap_or(false);
                let name = spec.name.clone();
                match self.provider.register(spec, replace).await {
                    Ok(()) => {
                        let mut content = EntityMap::new();
                        content.insert(DYNRT_KERNEL, box_reflect(name));
                        Ok(Some(ok_reply(
                            msg,
                            MSG_DYNRT_REGISTER_KERNEL_REPLY,
                            content,
                        )))
                    }
                    Err(e) => Ok(Some(err_reply(
                        msg,
                        MSG_DYNRT_REGISTER_KERNEL_REPLY,
                        &e.to_string(),
                    ))),
                }
            }
            MSG_DYNRT_REMOVE_KERNEL_REQUEST => {
                let name = msg
                    .content
                    .get(DYNRT_KERNEL)
                    .and_then(|v| v.reflect_scalar_string())
                    .ok_or_else(|| {
                        ServerExtensionError::NotFound(format!("missing {DYNRT_KERNEL} name"))
                    })?;
                match self.provider.remove(&name).await {
                    Ok(()) => {
                        let mut content = EntityMap::new();
                        content.insert(DYNRT_KERNEL, box_reflect(name));
                        Ok(Some(ok_reply(msg, MSG_DYNRT_REMOVE_KERNEL_REPLY, content)))
                    }
                    Err(e) => Ok(Some(err_reply(
                        msg,
                        MSG_DYNRT_REMOVE_KERNEL_REPLY,
                        &e.to_string(),
                    ))),
                }
            }
            MSG_DYNRT_SET_KERNEL_ENABLED_REQUEST => {
                let name = msg
                    .content
                    .get(DYNRT_KERNEL)
                    .and_then(|v| v.reflect_scalar_string())
                    .ok_or_else(|| {
                        ServerExtensionError::NotFound(format!("missing {DYNRT_KERNEL} name"))
                    })?;
                let enabled = msg
                    .content
                    .get(DYNRT_ENABLED)
                    .and_then(|v| v.reflect_scalar_bool())
                    .ok_or_else(|| {
                        ServerExtensionError::NotFound(format!("missing {DYNRT_ENABLED} flag"))
                    })?;
                match self.provider.set_enabled(&name, enabled).await {
                    Ok(()) => {
                        let mut content = EntityMap::new();
                        content.insert(DYNRT_KERNEL, box_reflect(name));
                        content.insert(DYNRT_ENABLED, box_reflect(enabled));
                        Ok(Some(ok_reply(
                            msg,
                            MSG_DYNRT_SET_KERNEL_ENABLED_REPLY,
                            content,
                        )))
                    }
                    Err(e) => Ok(Some(err_reply(
                        msg,
                        MSG_DYNRT_SET_KERNEL_ENABLED_REPLY,
                        &e.to_string(),
                    ))),
                }
            }
            _ => Ok(None),
        }
    }
}
