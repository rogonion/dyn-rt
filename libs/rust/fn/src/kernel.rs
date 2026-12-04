//! `FnKernel` (ADR 0011): the `KernelDispatcher` of the in-program fn
//! runtime. Standalone (usable in a polyglot runtime) — the registry mapping
//! `metadata.dynrt.fn` slugs to [`Handler`]s, the constant function signature
//! every in-program function must have: `(ctx, args) → result entity`.
//! Serves the callable kind only: script cells get an explicit
//! `unsupported_signature`, never a fallback. `prepare` is the resolution
//! step: it records the resolved kernel id (`fn`) at `metadata.dynrt.kernel`
//! and fails with [`KernelDispatcherError::NotFound`] when the cell hints at another
//! kernel. Missing required args → [`FnError::MissingArg`]; unknown slug →
//! [`KernelDispatcherError::NotFound`]. Hooks (`dynrt:hooks` in the context) are driven
//! by the dispatcher around the handler call, like any dispatcher adapter.

use std::collections::HashMap;
use std::fmt;

use async_trait::async_trait;
use dyn_rt_reflect::Reflect;

use crate::locator::FN_ID;
use dyn_rt_notebook_runtime::adapters::contexts::map::MapContext;
use dyn_rt_notebook_runtime::adapters::contexts::overlay::OverlayContext;
use dyn_rt_notebook_runtime::adapters::hooks::{hook_cell, hook_cell_with_input, hooks_from};
use dyn_rt_notebook_runtime::adapters::keys::{
    CTX_DISPATCHER_DESCRIPTOR, CTX_DISPATCHER_KERNELS, CTX_DYNRT, HOOK_BEGIN, HOOK_END, HOOK_OUTPUT,
};
use dyn_rt_notebook_runtime::adapters::kind::ExecutionKind;
use dyn_rt_notebook_runtime::adapters::runtimes::{Handler, InlineHandler};
use dyn_rt_notebook_runtime::domain::nbformat::{
    CELL_METADATA, DYNRT_ARGS, DYNRT_FN, DYNRT_HANDLER, DYNRT_HOOK, DYNRT_KERNEL, DYNRT_METADATA,
};
use dyn_rt_notebook_runtime::domain::{
    Context, EntityMap, KernelDispatcher, KernelDispatcherError, PreparedCell,
    UnsupportedSignature, box_reflect, kernel_id_of, set_dynrt,
};
use dyn_rt_notebook_runtime::entity_map;

/// The fn kernel's adapter-owned error enum, boxed into `KernelDispatcherError::Adapter`.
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

    fn full_context(&self) -> OverlayContext {
        let mut answers = EntityMap::new();
        answers.insert(CTX_DISPATCHER_DESCRIPTOR, box_reflect(self.descriptor()));
        answers.insert(CTX_DISPATCHER_KERNELS, box_reflect(vec![self.descriptor()]));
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
impl KernelDispatcher for FnKernel {
    fn id(&self) -> &str {
        FN_ID
    }

    fn descriptor(&self) -> EntityMap {
        entity_map! {
            "id" => FN_ID.to_string(),
            "kind" => "dispatcher".to_string(),
            "contracts" => vec!["callable".to_string()],
            "languages" => vec!["rust".to_string()],
        }
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        Ok(Box::new(self.full_context()))
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        // resolution: a cell hinting at a different kernel id has no kernel here
        if let Some(hint) = kernel_id_of(cell) {
            if hint != FN_ID {
                return Err(KernelDispatcherError::NotFound(format!(
                    "cell requests kernel {hint:?}; this dispatcher serves {FN_ID:?}"
                )));
            }
        }
        let mut cell = cell.clone();
        set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect(FN_ID.to_string()));
        Ok(PreparedCell {
            cell,
            context: Box::new(self.full_context()),
        })
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let kind = ExecutionKind::of(cell);
        if kind != ExecutionKind::Callable {
            return Err(KernelDispatcherError::Adapter(Box::new(
                UnsupportedSignature(kind.as_str().to_string()),
            )));
        }
        let dynrt = Self::dynrt_of(cell);
        let args = Self::args_of(cell);
        // an inline handler payload rides in the cell itself and takes
        // precedence over the registry slug
        let inline = dynrt
            .and_then(|d| d.get(DYNRT_HANDLER))
            .and_then(|h| h.reflect_as_any().downcast_ref::<InlineHandler>());
        let handler: &dyn Handler = if let Some(inline) = inline {
            &*inline.0
        } else {
            let slug = dynrt.and_then(|d| d.get_str(DYNRT_FN)).ok_or_else(|| {
                KernelDispatcherError::NotFound(
                    "callable cell has no metadata.dynrt.fn".to_string(),
                )
            })?;
            let entry = self.registry.get(slug).ok_or_else(|| {
                KernelDispatcherError::NotFound(format!("no fn registered for slug {slug:?}"))
            })?;
            for required in &entry.required_args {
                if !args.contains_key(required) {
                    return Err(KernelDispatcherError::Adapter(Box::new(
                        FnError::MissingArg {
                            slug: slug.to_string(),
                            arg: required.clone(),
                        },
                    )));
                }
            }
            &*entry.handler
        };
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
        let mut result = handler.call(ctx, &args).await?;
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

    async fn execute_events(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
        sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
    ) -> Result<EntityMap, KernelDispatcherError> {
        // run the plain execution, then stream the result's `outputs` array
        // (nbformat cell outputs) as events BEFORE the final Result — the
        // iopub-then-reply order
        let out = self.execute(cell, ctx).await?;
        emit_output_events(&out, sink);
        sink.emit(
            dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent::Result {
                data: out.clone(),
            },
        );
        Ok(out)
    }
}

/// Emit one event per entry of the result entity's `outputs` array
/// (`stream` → [`OutputEvent::Stream`], `error` → [`OutputEvent::Error`],
/// `execute_result`/other → [`OutputEvent::Result`] with the `data` entity).
fn emit_output_events(
    result: &EntityMap,
    sink: &dyn dyn_rt_notebook_runtime::domain::ports::channel::EventSink,
) {
    use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
    let Some(outputs) = result.get(dyn_rt_notebook_runtime::domain::nbformat::CELL_OUTPUTS) else {
        return;
    };
    if let dyn_rt_reflect::ReflectRef::Sequence(seq) = outputs.reflect_ref() {
        for item in seq.reflect_iter() {
            let Some(output) = item.reflect_as_any().downcast_ref::<EntityMap>() else {
                continue;
            };
            match output
                .get("output_type")
                .and_then(|v| v.reflect_scalar_string())
                .as_deref()
            {
                Some("stream") => sink.emit(OutputEvent::Stream {
                    name: output
                        .get("name")
                        .and_then(|v| v.reflect_scalar_string())
                        .unwrap_or_else(|| "stdout".to_string()),
                    text: output
                        .get("text")
                        .and_then(|v| v.reflect_scalar_string())
                        .unwrap_or_default(),
                }),
                Some("error") => sink.emit(OutputEvent::Error {
                    ename: output
                        .get("ename")
                        .and_then(|v| v.reflect_scalar_string())
                        .unwrap_or_else(|| "Error".to_string()),
                    evalue: output
                        .get("evalue")
                        .and_then(|v| v.reflect_scalar_string())
                        .unwrap_or_default(),
                }),
                _ => {
                    if let Some(data) = output.get("data") {
                        if let Some(data) = data.reflect_as_any().downcast_ref::<EntityMap>() {
                            sink.emit(OutputEvent::Result { data: data.clone() });
                        }
                    }
                }
            }
        }
    }
}
