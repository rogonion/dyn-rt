//! `FnKernel` (ADR 0011): the `Kernel` of the in-program fn runtime.
//! Standalone (usable in a polyglot runtime) — the registry mapping
//! `metadata.dynrt.fn` slugs to [`Handler`]s, the constant function signature
//! every in-program function must have: `(ctx, args) → result entity`.
//! Serves the callable kind only: script cells get an explicit
//! `unsupported_signature`, never a fallback. Missing required args →
//! [`FnError::MissingArg`]; unknown slug → [`KernelError::NotFound`]. Hooks
//! (`dynrt:hooks` in the context) are driven by the kernel around the handler
//! call, like any kernel adapter.

use std::collections::HashMap;
use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::adapters::contexts::map::MapContext;
use crate::adapters::contexts::overlay::OverlayContext;
use crate::adapters::hooks::{hook_cell, hook_cell_with_input, hooks_from};
use crate::adapters::keys::{
    CTX_DYNRT, CTX_KERNEL_DESCRIPTOR, CTX_KERNEL_KERNELS, HOOK_BEGIN, HOOK_END, HOOK_OUTPUT,
};
use crate::adapters::kind::ExecutionKind;
use crate::adapters::locators::fn_locator::FN_ID;
use crate::adapters::runtimes::Handler;
use crate::domain::nbformat::{CELL_METADATA, DYNRT_ARGS, DYNRT_FN, DYNRT_HOOK, DYNRT_METADATA};
use crate::domain::{
    Context, EntityMap, Kernel, KernelError, PreparedCell, UnsupportedSignature, box_reflect,
};
use crate::entity_map;

/// The fn kernel's adapter-owned error enum, boxed into `KernelError::Adapter`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FnError {
    MissingArg { slug: String, arg: String },
}

impl fmt::Display for FnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FnError::MissingArg { slug, arg } => {
                write!(f, "missing required arg {arg:?} for fn {slug:?}")
            }
        }
    }
}

impl std::error::Error for FnError {}

/// One registered function: its required arg keys + the handler.
pub struct FnEntry {
    pub required_args: Vec<String>,
    pub handler: Box<dyn Handler>,
}

pub struct FnKernel {
    pub registry: HashMap<String, FnEntry>,
    /// Host capabilities exposed through the kernel's contexts.
    pub capabilities: EntityMap,
}

impl FnKernel {
    pub fn new() -> Self {
        FnKernel {
            registry: HashMap::new(),
            capabilities: EntityMap::new(),
        }
    }

    pub fn register(
        mut self,
        slug: &str,
        required_args: &[&str],
        handler: Box<dyn Handler>,
    ) -> Self {
        self.registry.insert(
            slug.to_string(),
            FnEntry {
                required_args: required_args.iter().map(|s| s.to_string()).collect(),
                handler,
            },
        );
        self
    }

    pub fn with_capability<T: Reflect + 'static>(mut self, key: &str, value: T) -> Self {
        self.capabilities.insert(key, box_reflect(value));
        self
    }

    /// The kernel's descriptor entity (standard `DESC_*` keys).
    pub fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "kernel".to_string(),
            "contracts" => vec!["callable".to_string()],
            "languages" => vec!["rust".to_string()],
        }
    }

    fn full_context(&self) -> OverlayContext {
        let mut answers = EntityMap::new();
        answers.insert(CTX_KERNEL_DESCRIPTOR, box_reflect(self.descriptor()));
        answers.insert(CTX_KERNEL_KERNELS, box_reflect(vec![self.descriptor()]));
        // split capabilities: reserved framework keys (dynrt:hooks, …) ride on
        // the overlay; host capability keys go to the inner MapContext
        let mut host = EntityMap::new();
        for (key, value) in self.capabilities.iter() {
            if key.starts_with(CTX_DYNRT) {
                answers.insert(key, value.reflect_clone());
            } else {
                host.insert(key, value.reflect_clone());
            }
        }
        OverlayContext {
            answers,
            inner: Box::new(MapContext::new(host)),
        }
    }

    fn dynrt_of(cell: &EntityMap) -> Option<&EntityMap> {
        cell.get(CELL_METADATA)
            .and_then(|m| m.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|m| m.get(DYNRT_METADATA))
            .and_then(|d| d.reflect_as_any().downcast_ref::<EntityMap>())
    }

    fn args_of(cell: &EntityMap) -> EntityMap {
        Self::dynrt_of(cell)
            .and_then(|d| d.get(DYNRT_ARGS))
            .and_then(|a| a.reflect_as_any().downcast_ref::<EntityMap>())
            .cloned()
            .unwrap_or_default()
    }
}

impl Default for FnKernel {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl Kernel for FnKernel {
    fn id(&self) -> &str {
        FN_ID
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(self.full_context()))
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelError> {
        Ok(PreparedCell {
            cell: cell.clone(),
            context: Box::new(self.full_context()),
        })
    }

    async fn execute(&self, cell: &EntityMap, ctx: &dyn Context) -> Result<EntityMap, KernelError> {
        let kind = ExecutionKind::of(cell);
        if kind != ExecutionKind::Callable {
            return Err(KernelError::Adapter(Box::new(UnsupportedSignature(
                kind.as_str().to_string(),
            ))));
        }
        let slug = Self::dynrt_of(cell)
            .and_then(|d| d.get_str(DYNRT_FN))
            .ok_or_else(|| {
                KernelError::NotFound("callable cell has no metadata.dynrt.fn".to_string())
            })?;
        let entry = self
            .registry
            .get(slug)
            .ok_or_else(|| KernelError::NotFound(format!("no fn registered for slug {slug:?}")))?;
        let args = Self::args_of(cell);
        for required in &entry.required_args {
            if !args.contains_key(required) {
                return Err(KernelError::Adapter(Box::new(FnError::MissingArg {
                    slug: slug.to_string(),
                    arg: required.clone(),
                })));
            }
        }
        // hooks are this adapter's policy: begin before, output/end after —
        // but never for hook cells themselves (they carry metadata.dynrt.hook)
        let is_hook = Self::dynrt_of(cell).is_some_and(|d| d.contains_key(DYNRT_HOOK));
        let hooks = if is_hook {
            None
        } else {
            hooks_from(ctx).await?
        };
        if let Some(hooks) = &hooks {
            if let Some(begin) = hook_cell(hooks, HOOK_BEGIN) {
                self.execute(&hook_cell_with_input(begin, HOOK_BEGIN, None), ctx)
                    .await?;
            }
        }
        let mut result = entry.handler.call(ctx, &args).await?;
        if let Some(hooks) = &hooks {
            if let Some(output) = hook_cell(hooks, HOOK_OUTPUT) {
                let transformed = self
                    .execute(
                        &hook_cell_with_input(output, HOOK_OUTPUT, Some(&result)),
                        ctx,
                    )
                    .await?;
                if !transformed.is_empty() {
                    result = transformed;
                }
            }
            if let Some(end) = hook_cell(hooks, HOOK_END) {
                self.execute(&hook_cell_with_input(end, HOOK_END, None), ctx)
                    .await?;
            }
        }
        Ok(result)
    }
}
