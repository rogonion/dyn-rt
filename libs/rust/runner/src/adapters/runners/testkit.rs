//! Testkit fakes for the runner ports — together a complete mock runner to
//! wire into `Runner::new` in tests and examples.
//!
//! - `MockLocator`: map-backed `Locator` (reference `{notebook, cell}` → key).
//! - `MockKernel`: a small registry serving BOTH execution kinds — `script`
//!   cells get canned nbformat-keyed output entities, `callable` cells
//!   (`metadata.dynrt.fn` slug) dispatch to a `MockHandler`. It tracks
//!   lineage (`cells`, exposed via its `MockContext` under the `dynrt:kernel.*`
//!   keys) and can drive a DAG `flow` chain underneath a single `execute`
//!   call, reusing `application::execute_cell` for each next cell — exactly
//!   how real notebook/job-system kernel adapters work.
//! - `TestkitError`: the adapter-OWNED error enum, boxed into
//!   `KernelError::Adapter` (the standard extension mechanism).
//!
//! Drive runs with [`crate::adapters::block_on::block_on`], a std-only driver
//! for the ports' futures (fine for fakes whose futures never pend on IO).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_reflect::{Reflect, as_sequence};

use crate::application::execute_cell;
use crate::domain::keys::{
    CTX_CELL, CTX_DYNRT, CTX_HOOKS, CTX_KERNEL_CELL, CTX_KERNEL_CELLS, CTX_KERNEL_DESCRIPTOR,
    CTX_KERNEL_KERNELS, CTX_KERNEL_LAST_CELL, CTX_RUN,
};
use crate::domain::nbformat::{
    CELL_ID, CELL_METADATA, DYNRT_ARGS, DYNRT_FN, DYNRT_HOOK, DYNRT_METADATA,
};
use crate::domain::{
    BoxFuture, CapabilityNotFound, Context, EntityMap, ExecutionKind, Kernel, KernelError, Locator,
    LocatorError, RunInfo, box_reflect,
};
use crate::entity_map;

// ---------------------------------------------------------------------------
// TestkitError: the adapter-owned error enum, boxed into KernelError::Adapter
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

/// Box a testkit error into the base kernel error (standard extension).
pub fn adapter_error(err: TestkitError) -> KernelError {
    KernelError::Adapter(Box::new(err))
}

// ---------------------------------------------------------------------------
// MockLocator: reference entity {notebook, cell} → key "notebook/cell"
// ---------------------------------------------------------------------------

pub struct MockLocator {
    pub cells: HashMap<String, EntityMap>,
}

impl MockLocator {
    pub fn new() -> Self {
        MockLocator {
            cells: HashMap::new(),
        }
    }

    /// Register `cell` under the reference `{notebook, cell}` it resolves to.
    pub fn add(&mut self, notebook: &str, cell: &str, resolved: EntityMap) {
        self.cells.insert(format!("{notebook}/{cell}"), resolved);
    }
}

impl Default for MockLocator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait(?Send)]
impl Locator for MockLocator {
    async fn locate(&self, reference: &EntityMap) -> Result<EntityMap, LocatorError> {
        let notebook = reference.get_str("notebook").unwrap_or("");
        let cell = reference.get_str("cell").unwrap_or("");
        let key = format!("{notebook}/{cell}");
        self.cells
            .get(&key)
            .cloned()
            .ok_or(LocatorError::NotFound(key))
    }
}

// ---------------------------------------------------------------------------
// MockHandler: a callable handler — (context, args) → future of result
// ---------------------------------------------------------------------------

pub type MockHandler = Rc<
    dyn for<'a> Fn(&'a dyn Context, &'a EntityMap) -> BoxFuture<'a, Result<EntityMap, KernelError>>,
>;

/// Wrap a synchronous handler as a `MockHandler`.
pub fn handler<F>(f: F) -> MockHandler
where
    F: for<'a> Fn(&'a dyn Context, &'a EntityMap) -> Result<EntityMap, KernelError> + 'static,
{
    Rc::new(move |ctx, args| Box::pin(std::future::ready(f(ctx, args))))
}

/// A handler that records `label` (plus `(input)` when args carry an `input`)
/// into `log` and returns `respond` (or an empty entity).
pub fn recording_handler(
    log: Rc<RefCell<Vec<String>>>,
    label: &'static str,
    respond: Option<EntityMap>,
) -> MockHandler {
    Rc::new(move |_ctx, args| {
        // the handler receives the cell's metadata.dynrt.args entity directly
        let has_input = args.contains_key("input");
        log.borrow_mut().push(if has_input {
            format!("{label}(input)")
        } else {
            label.to_string()
        });
        let result = respond.clone().unwrap_or_default();
        Box::pin(std::future::ready(Ok(result)))
    })
}

// ---------------------------------------------------------------------------
// MockContext: host capabilities + dynrt:kernel.* lineage keys
// ---------------------------------------------------------------------------

/// The standard capability-miss error (recognized by the runner's
/// `is_capability_not_found`).
fn cnf(key: &str) -> KernelError {
    KernelError::Adapter(Box::new(CapabilityNotFound(key.to_string())))
}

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
    ) -> Result<Box<dyn Reflect>, KernelError> {
        match key {
            CTX_CELL => self.cell.clone().map(box_reflect).ok_or_else(|| cnf(key)),
            CTX_RUN => self.run.clone().map(box_reflect).ok_or_else(|| cnf(key)),
            CTX_KERNEL_DESCRIPTOR => Ok(box_reflect(self.descriptor.clone())),
            CTX_KERNEL_KERNELS => Ok(box_reflect(self.kernels.clone())),
            CTX_KERNEL_CELLS => Ok(box_reflect(self.cells.borrow().clone())),
            CTX_KERNEL_LAST_CELL => match self.cells.borrow().last() {
                Some(cell) => Ok(box_reflect(cell.clone())),
                None => Err(cnf(key)),
            },
            CTX_KERNEL_CELL => {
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
// MockKernel: registry serving script + callable, with lineage and a DAG flow
// ---------------------------------------------------------------------------

pub struct MockKernel {
    pub descriptor: EntityMap,
    pub kernels: Vec<String>,
    /// Host capabilities exposed through the kernel's contexts.
    pub capabilities: EntityMap,
    /// callable slug → handler.
    pub handlers: HashMap<String, MockHandler>,
    /// script cell id → canned output items.
    pub script_outputs: HashMap<String, Vec<EntityMap>>,
    /// script cell id → canned failure.
    pub script_errors: HashMap<String, TestkitError>,
    /// Which execution kinds this kernel serves.
    pub served: Vec<ExecutionKind>,
    /// DAG chain: after executing a flow cell, the next flow cell runs
    /// underneath the same `execute` call (via `execute_cell`).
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

    pub fn with_handler(mut self, slug: &str, handler: MockHandler) -> Self {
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
            run: Some(RunInfo::new().to_entity()),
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
impl Kernel for MockKernel {
    async fn context(&self) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(self.mock_context(None)))
    }

    async fn next_context(&self, cell: &EntityMap) -> Result<Box<dyn Context>, KernelError> {
        Ok(Box::new(self.mock_context(Some(cell))))
    }

    async fn execute(&self, cell: &EntityMap) -> Result<EntityMap, KernelError> {
        let kind = ExecutionKind::of(cell);
        if !self.served.contains(&kind) {
            return Err(adapter_error(TestkitError::UnsupportedSignature(
                kind.as_str().to_string(),
            )));
        }
        let is_hook = Self::dynrt_of(cell).is_some_and(|dynrt| dynrt.contains_key(DYNRT_HOOK));
        let result = match kind {
            ExecutionKind::Callable => {
                let slug = Self::dynrt_of(cell)
                    .and_then(|dynrt| dynrt.get_str(DYNRT_FN))
                    .ok_or_else(|| {
                        KernelError::NotFound("callable cell has no metadata.dynrt.fn".to_string())
                    })?;
                let handler = self.handlers.get(slug).ok_or_else(|| {
                    KernelError::NotFound(format!("no handler for slug {slug:?}"))
                })?;
                let args = Self::args_of(cell);
                let ctx = self.next_context(cell).await?;
                handler(ctx.as_ref(), &args).await?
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
        // lineage: record non-hook cells, then follow the DAG flow underneath
        // this same execute call
        if !is_hook {
            self.executions
                .borrow_mut()
                .push(cell.get_str(CELL_ID).unwrap_or("").to_string());
            self.cells.borrow_mut().push(cell.clone());
            if let Some(next) = self.next_in_flow(cell) {
                let depth = self.cells.borrow().len();
                if depth >= self.max_depth {
                    return Err(adapter_error(TestkitError::BudgetExceeded(self.max_depth)));
                }
                let merged = execute_cell(self, &next)
                    .await
                    .map_err(|err| KernelError::Adapter(Box::new(err)))?;
                let mut all_outputs = outputs_of(&result);
                all_outputs.extend(outputs_of(&merged));
                return Ok(entity_map! { "outputs" => all_outputs });
            }
        }
        Ok(result)
    }
}
