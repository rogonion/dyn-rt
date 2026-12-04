//! Testkit fakes for the notebook-runtime ports — together a complete mock notebook runtime to
//! wire into `NotebookRuntime::new` in tests and examples.
//!
//! - `MockSource`: map-backed `SourceService` (reference `{notebook, cell}` → key).
//! - `MockContents`: map-backed `ContentsService` with full CRUD — a managing
//!   contents store (reference `{id}` → content), for tests of the
//!   contents registry/routing.
//! - `MockKernel`: a small registry — `script` cells get canned
//!   nbformat-keyed output entities, `callable` cells (`metadata.dynrt.fn`
//!   slug) dispatch to a [`Handler`]. It drives the `dynrt:hooks` hooks
//!   ITSELF around its own `execute` (begin/output/end) — demonstrating that
//!   hooks are adapter policy, not runtime policy — tracks lineage
//!   (`cells`, exposed via its `MockContext` under the `dynrt:dispatcher.*`
//!   keys), and can drive a DAG `flow` chain underneath a single `execute`
//!   call, reusing the `NotebookCellExecutor::execute_cell` blanket (prepare +
//!   execute) for each next cell.
//! - `TestkitError`: the adapter-OWNED error enum, boxed into
//!   `KernelDispatcherError::Adapter` (the standard extension mechanism).
//!
//! Drive runs with [`crate::adapters::block_on::block_on`], a std-only driver
//! for futures (fine for fakes whose futures never pend on IO).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{Reflect, as_sequence};

use crate::adapters::hooks::{hook_cell, hook_cell_with_input, hooks_from};
use crate::adapters::keys::{
    CTX_CELL, CTX_DISPATCHER_CELL, CTX_DISPATCHER_CELLS, CTX_DISPATCHER_DESCRIPTOR,
    CTX_DISPATCHER_KERNELS, CTX_DISPATCHER_LAST_CELL, CTX_DYNRT, CTX_HOOKS, CTX_RUN, HOOK_BEGIN,
    HOOK_END, HOOK_OUTPUT,
};
use crate::adapters::kind::ExecutionKind;
use crate::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_ARGS, DYNRT_FN, DYNRT_HOOK, DYNRT_KERNEL, DYNRT_METADATA,
};
use crate::domain::{
    CapabilityNotFound, Context, EntityMap, KernelDispatcher, KernelDispatcherError,
    NotebookCellExecutor, NotebookCellExecutorError, PreparedCell, SourceError, SourceService,
    box_reflect, kernel_id_of, set_dynrt,
};
use crate::entity_map;

// ---------------------------------------------------------------------------
// TestkitError: the adapter-owned error enum, boxed into KernelDispatcherError::Adapter
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestkitError {
    UnsupportedSignature(String),
    Execute(String),
    BudgetExceeded(usize),
}

impl fmt::Display for TestkitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TestkitError::UnsupportedSignature(kind) => write!(f, "unsupported signature: {kind}"),
            TestkitError::Execute(msg) => write!(f, "execution failed: {msg}"),
            TestkitError::BudgetExceeded(max) => write!(f, "budget exceeded: max depth {max}"),
        }
    }
}

impl std::error::Error for TestkitError {}

/// Box a testkit error into the base dispatcher error (standard extension).
pub fn adapter_error(err: TestkitError) -> KernelDispatcherError {
    KernelDispatcherError::Adapter(Box::new(err))
}

/// The standard capability-miss error (recognized by hooks lookups etc.).
fn cnf(key: &str) -> KernelDispatcherError {
    KernelDispatcherError::Adapter(Box::new(CapabilityNotFound(key.to_string())))
}

// ---------------------------------------------------------------------------
// MockSource: reference entity {notebook, cell} → key "notebook/cell"
// ---------------------------------------------------------------------------

pub struct MockSource {
    pub cells: HashMap<String, EntityMap>,
}

impl MockSource {
    pub fn new() -> Self {
        MockSource {
            cells: HashMap::new(),
        }
    }

    /// Register `cell` under the reference `{notebook, cell}` it resolves to.
    pub fn add(&mut self, notebook: &str, cell: &str, resolved: EntityMap) {
        self.cells.insert(format!("{notebook}/{cell}"), resolved);
    }
}

impl Default for MockSource {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl SourceService for MockSource {
    fn id(&self) -> &str {
        "mock"
    }

    async fn retrieve(&self, reference: &EntityMap) -> Result<EntityMap, SourceError> {
        let notebook = reference.get_str("notebook").unwrap_or("");
        let cell = reference.get_str("cell").unwrap_or("");
        let key = format!("{notebook}/{cell}");
        self.cells
            .get(&key)
            .cloned()
            .ok_or(SourceError::NotFound(key))
    }
}

/// A map-backed `ContentsService` with full CRUD: reference `{id}` → content.
pub struct MockContents {
    pub store: RefCell<HashMap<String, EntityMap>>,
}

impl MockContents {
    pub fn new() -> Self {
        MockContents {
            store: RefCell::new(HashMap::new()),
        }
    }
}

impl Default for MockContents {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl crate::domain::ContentsService for MockContents {
    fn id(&self) -> &str {
        "mock-contents"
    }

    async fn retrieve(
        &self,
        reference: &EntityMap,
    ) -> Result<EntityMap, crate::domain::ContentsError> {
        let key = reference.get_str("id").unwrap_or("").to_string();
        self.store
            .borrow()
            .get(&key)
            .cloned()
            .ok_or(crate::domain::ContentsError::NotFound(key))
    }

    async fn save(
        &self,
        reference: &EntityMap,
        content: &EntityMap,
    ) -> Result<(), crate::domain::ContentsError> {
        let key = reference
            .get_str("id")
            .ok_or(crate::domain::ContentsError::UnsupportedReference(
                "reference missing 'id'".to_string(),
            ))?
            .to_string();
        self.store.borrow_mut().insert(key, content.clone());
        Ok(())
    }

    async fn delete(&self, reference: &EntityMap) -> Result<(), crate::domain::ContentsError> {
        let key = reference.get_str("id").unwrap_or("").to_string();
        self.store
            .borrow_mut()
            .remove(&key)
            .map(|_| ())
            .ok_or(crate::domain::ContentsError::NotFound(key))
    }

    async fn list(&self) -> Result<Vec<EntityMap>, crate::domain::ContentsError> {
        Ok(self
            .store
            .borrow()
            .keys()
            .map(|k| crate::entity_map! { "id" => k.clone() })
            .collect())
    }
}

// ---------------------------------------------------------------------------
// Handler: shared with the fn runtime (defined in `runtimes/mod.rs`)
// ---------------------------------------------------------------------------

pub use super::{Handler, handler};

/// A handler that records `label` (plus `(input)` when args carry an `input`)
/// into `log` and returns `respond` (or an empty entity).
pub fn recording_handler(
    log: Rc<RefCell<Vec<String>>>,
    label: &'static str,
    respond: Option<EntityMap>,
) -> Box<dyn Handler> {
    struct Rec {
        log: Rc<RefCell<Vec<String>>>,
        label: &'static str,
        respond: Option<EntityMap>,
    }
    #[async_trait(?Send)]
    impl Handler for Rec {
        async fn call(
            &self,
            _ctx: &dyn Context,
            args: &EntityMap,
        ) -> Result<EntityMap, KernelDispatcherError> {
            // the handler receives the cell's metadata.dynrt.args entity directly
            let has_input = args.contains_key("input");
            self.log.borrow_mut().push(if has_input {
                format!("{}(input)", self.label)
            } else {
                self.label.to_string()
            });
            Ok(self.respond.clone().unwrap_or_default())
        }
    }
    Box::new(Rec {
        log,
        label,
        respond,
    })
}

// ---------------------------------------------------------------------------
// MockContext: host capabilities + dynrt:cell/run + dynrt:dispatcher.* lineage
// ---------------------------------------------------------------------------

pub struct MockContext {
    pub host: EntityMap,
    pub descriptor: EntityMap,
    pub kernels: Vec<String>,
    pub cells: Rc<RefCell<Vec<EntityMap>>>,
    /// The cell this context was built for (`dynrt:cell`).
    pub cell: Option<EntityMap>,
    /// Run info (`dynrt:run`).
    pub run: Option<EntityMap>,
}

#[async_trait(?Send)]
impl Context for MockContext {
    async fn get(
        &self,
        key: &str,
        args: Option<&EntityMap>,
    ) -> Result<Box<dyn Reflect>, KernelDispatcherError> {
        match key {
            CTX_CELL => self.cell.clone().map(box_reflect).ok_or_else(|| cnf(key)),
            CTX_RUN => self.run.clone().map(box_reflect).ok_or_else(|| cnf(key)),
            CTX_DISPATCHER_DESCRIPTOR => Ok(box_reflect(self.descriptor.clone())),
            CTX_DISPATCHER_KERNELS => Ok(box_reflect(self.kernels.clone())),
            CTX_DISPATCHER_CELLS => Ok(box_reflect(self.cells.borrow().clone())),
            CTX_DISPATCHER_LAST_CELL => match self.cells.borrow().last() {
                Some(cell) => Ok(box_reflect(cell.clone())),
                None => Err(cnf(key)),
            },
            CTX_DISPATCHER_CELL => {
                let cells = self.cells.borrow();
                let args = args.ok_or_else(|| cnf(&format!("{key} needs args {{id|index}}")))?;
                if let Some(id) = args.get_str("id") {
                    cells
                        .iter()
                        .find(|cell| cell.get_str(CELL_ID) == Some(id))
                        .cloned()
                        .map(box_reflect)
                        .ok_or_else(|| cnf(key))
                } else if let Some(index) = args.get_i64("index") {
                    cells
                        .get(index as usize)
                        .cloned()
                        .map(box_reflect)
                        .ok_or_else(|| cnf(key))
                } else {
                    Err(cnf(&format!("{key} needs args {{id|index}}")))
                }
            }
            CTX_HOOKS => match self.host.get(key) {
                Some(value) => Ok(value.reflect_clone()),
                None => Err(cnf(key)),
            },
            k if k.starts_with(CTX_DYNRT) => Err(cnf(k)),
            _ => match self.host.get(key) {
                Some(value) => Ok(value.reflect_clone()),
                None => Err(cnf(key)),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// MockKernel: registry serving script + callable, driving its own hooks,
// with lineage and a DAG flow
// ---------------------------------------------------------------------------

pub struct MockKernel {
    pub descriptor: EntityMap,
    pub kernels: Vec<String>,
    /// Host capabilities exposed through the dispatcher's contexts (including
    /// `dynrt:hooks` when hooks are wanted).
    pub capabilities: EntityMap,
    /// callable slug → handler.
    pub handlers: HashMap<String, Box<dyn Handler>>,
    /// script cell id → canned output items.
    pub script_outputs: HashMap<String, Vec<EntityMap>>,
    /// script cell id → canned failure.
    pub script_errors: HashMap<String, TestkitError>,
    /// Which execution kinds this dispatcher serves.
    pub served: Vec<ExecutionKind>,
    /// DAG chain: after executing a flow cell, the next flow cell runs
    /// underneath the same `execute` call (via `NotebookCellExecutor::execute_cell`).
    pub flow: Vec<EntityMap>,
    pub max_depth: usize,
    /// Lineage: non-hook cells executed, in order.
    pub cells: Rc<RefCell<Vec<EntityMap>>>,
    /// Log of executed non-hook cell ids, in order.
    pub executions: Rc<RefCell<Vec<String>>>,
}

impl MockKernel {
    pub fn new() -> Self {
        MockKernel {
            descriptor: entity_map! { "kind" => "mock-kernel".to_string() },
            kernels: vec!["mock".to_string()],
            capabilities: EntityMap::new(),
            handlers: HashMap::new(),
            script_outputs: HashMap::new(),
            script_errors: HashMap::new(),
            served: vec![ExecutionKind::Script, ExecutionKind::Callable],
            flow: Vec::new(),
            max_depth: 64,
            cells: Rc::new(RefCell::new(Vec::new())),
            executions: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub fn with_capability<T: Reflect + 'static>(mut self, key: &str, value: T) -> Self {
        self.capabilities.insert(key, box_reflect(value));
        self
    }

    /// Convenience: register the `dynrt:hooks` context entity.
    pub fn with_hooks(mut self, hooks: EntityMap) -> Self {
        self.capabilities.insert(CTX_HOOKS, box_reflect(hooks));
        self
    }

    pub fn with_handler(mut self, slug: &str, handler: Box<dyn Handler>) -> Self {
        self.handlers.insert(slug.to_string(), handler);
        self
    }

    pub fn with_script_outputs(mut self, cell_id: &str, items: Vec<EntityMap>) -> Self {
        self.script_outputs.insert(cell_id.to_string(), items);
        self
    }

    pub fn with_script_error(mut self, cell_id: &str, err: TestkitError) -> Self {
        self.script_errors.insert(cell_id.to_string(), err);
        self
    }

    pub fn serving(mut self, kinds: &[ExecutionKind]) -> Self {
        self.served = kinds.to_vec();
        self
    }

    pub fn with_flow(mut self, cells: Vec<EntityMap>) -> Self {
        self.flow = cells;
        self
    }

    pub fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    fn mock_context(&self, cell: Option<&EntityMap>) -> MockContext {
        MockContext {
            host: self.capabilities.clone(),
            descriptor: self.descriptor.clone(),
            kernels: self.kernels.clone(),
            cells: self.cells.clone(),
            cell: cell.cloned(),
            run: Some(crate::adapters::run::RunInfo::new().to_entity()),
        }
    }

    /// The cell's `metadata.dynrt` map, when present.
    fn dynrt_of(cell: &EntityMap) -> Option<&EntityMap> {
        cell.get(CELL_METADATA)
            .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|metadata| metadata.get(DYNRT_METADATA))
            .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
    }

    /// The cell's `metadata.dynrt.args`, or an empty entity.
    fn args_of(cell: &EntityMap) -> EntityMap {
        Self::dynrt_of(cell)
            .and_then(|dynrt| dynrt.get(DYNRT_ARGS))
            .and_then(|args| args.reflect_as_any().downcast_ref::<EntityMap>())
            .cloned()
            .unwrap_or_default()
    }

    /// The next flow cell after `cell`, by cell id.
    fn next_in_flow(&self, cell: &EntityMap) -> Option<EntityMap> {
        let id = cell.get_str(CELL_ID)?;
        let position = self
            .flow
            .iter()
            .position(|c| c.get_str(CELL_ID) == Some(id))?;
        self.flow.get(position + 1).cloned()
    }
}

impl Default for MockKernel {
    fn default() -> Self {
        Self::new()
    }
}

/// The `outputs` sequence of a script result entity, as owned entities.
fn outputs_of(result: &EntityMap) -> Vec<EntityMap> {
    result
        .get("outputs")
        .and_then(as_sequence)
        .map(|seq| {
            seq.reflect_iter()
                .filter_map(|item| item.reflect_as_any().downcast_ref::<EntityMap>().cloned())
                .collect()
        })
        .unwrap_or_default()
}

#[async_trait(?Send)]
impl KernelDispatcher for MockKernel {
    fn id(&self) -> &str {
        "mock"
    }

    async fn context(&self) -> Result<Box<dyn Context>, KernelDispatcherError> {
        Ok(Box::new(self.mock_context(None)))
    }

    async fn prepare(&self, cell: &EntityMap) -> Result<PreparedCell, KernelDispatcherError> {
        // resolution: a cell hinting at a different kernel id has no kernel here
        if let Some(hint) = kernel_id_of(cell) {
            if hint != "mock" {
                return Err(KernelDispatcherError::NotFound(format!(
                    "cell requests kernel {hint:?}; this dispatcher serves \"mock\""
                )));
            }
        }
        let mut cell = cell.clone();
        set_dynrt(&mut cell, DYNRT_KERNEL, box_reflect("mock".to_string()));
        let context = Box::new(self.mock_context(Some(&cell)));
        Ok(PreparedCell { cell, context })
    }

    async fn execute(
        &self,
        cell: &EntityMap,
        ctx: &dyn Context,
    ) -> Result<EntityMap, KernelDispatcherError> {
        let kind = ExecutionKind::of(cell);
        if !self.served.contains(&kind) {
            return Err(adapter_error(TestkitError::UnsupportedSignature(
                kind.as_str().to_string(),
            )));
        }
        let is_hook = Self::dynrt_of(cell).is_some_and(|dynrt| dynrt.contains_key(DYNRT_HOOK));
        // hooks are THIS adapter's policy: drive begin before, output/end after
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
        let mut result = match kind {
            ExecutionKind::Callable => {
                let slug = Self::dynrt_of(cell)
                    .and_then(|dynrt| dynrt.get_str(DYNRT_FN))
                    .ok_or_else(|| {
                        KernelDispatcherError::NotFound(
                            "callable cell has no metadata.dynrt.fn".to_string(),
                        )
                    })?;
                let handler = self.handlers.get(slug).ok_or_else(|| {
                    KernelDispatcherError::NotFound(format!("no handler for slug {slug:?}"))
                })?;
                handler.call(ctx, &Self::args_of(cell)).await?
            }
            ExecutionKind::Script => {
                let id = cell.get_str(CELL_ID).unwrap_or("");
                if let Some(err) = self.script_errors.get(id) {
                    return Err(adapter_error(err.clone()));
                }
                let items = self.script_outputs.get(id).cloned().unwrap_or_default();
                entity_map! {
                    "cell_id" => id.to_string(),
                    "outputs" => items,
                }
            }
        };
        if !is_hook {
            // lineage: record non-hook cells, then follow the DAG flow
            // underneath this same execute call
            self.executions
                .borrow_mut()
                .push(cell.get_str(CELL_ID).unwrap_or("").to_string());
            self.cells.borrow_mut().push(cell.clone());
            if let Some(next) = self.next_in_flow(cell) {
                let depth = self.cells.borrow().len();
                if depth >= self.max_depth {
                    return Err(adapter_error(TestkitError::BudgetExceeded(self.max_depth)));
                }
                let merged = self.execute_cell(&next).await.map_err(|err| match err {
                    // flatten: a dispatcher-originated failure stays a dispatcher error
                    NotebookCellExecutorError::Dispatcher(inner) => inner,
                    other => KernelDispatcherError::Adapter(Box::new(other)),
                })?;
                let mut all_outputs = outputs_of(&result);
                all_outputs.extend(outputs_of(&merged));
                result = entity_map! { "outputs" => all_outputs };
            }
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
        }
        Ok(result)
    }
}

// keep the hooks_entity re-export handy for tests/examples
pub use crate::adapters::hooks::hooks_entity as build_hooks_entity;
