//! `ComposedNotebookRuntime` (ADR 0011): the REFERENCE `NotebookRuntime`
//! provider adapter — composes the ports (`Locator` + `KernelDispatcher`)
//! into a runtime and exposes all three port references (with setters to
//! override them). The default `NotebookCellExecutor` delegates to the
//! dispatcher (`prepare` + `execute`); `set_cell_executor` swaps in a custom
//! executor (caching, metering, DAG-driving, …) without touching the rest.

use std::rc::Rc;

use async_trait::async_trait;

use crate::domain::{
    EntityMap, KernelDispatcher, Locator, NotebookCellExecutor, NotebookCellExecutorError,
    NotebookRuntime, PreparedCell,
};

/// The default cell executor: delegates to a shared dispatcher.
struct DispatcherCellExecutor(Rc<dyn KernelDispatcher>);

#[async_trait(?Send)]
impl NotebookCellExecutor for DispatcherCellExecutor {
    async fn prepare_cell(
        &self,
        cell: &EntityMap,
    ) -> Result<PreparedCell, NotebookCellExecutorError> {
        Ok(self.0.prepare(cell).await?)
    }

    async fn execute_cell(&self, cell: &EntityMap) -> Result<EntityMap, NotebookCellExecutorError> {
        let prepared = self.0.prepare(cell).await?;
        Ok(self
            .0
            .execute(&prepared.cell, prepared.context.as_ref())
            .await?)
    }

    async fn execute_cell_events(
        &self,
        cell: &EntityMap,
        sink: &dyn crate::domain::ports::channel::EventSink,
    ) -> Result<EntityMap, NotebookCellExecutorError> {
        // delegate to the dispatcher's execute_events so its streaming
        // override is honored
        let prepared = self.0.prepare(cell).await?;
        Ok(self
            .0
            .execute_events(&prepared.cell, prepared.context.as_ref(), sink)
            .await?)
    }
}

/// The reference `NotebookRuntime` provider: a locator + a dispatcher, with
/// the cell executor defaulting to the dispatcher itself.
pub struct ComposedNotebookRuntime {
    locator: Box<dyn Locator>,
    dispatcher: Rc<dyn KernelDispatcher>,
    cell_executor: Box<dyn NotebookCellExecutor>,
}

impl ComposedNotebookRuntime {
    pub fn new<L: Locator + 'static, D: KernelDispatcher + 'static>(
        locator: L,
        dispatcher: D,
    ) -> Self {
        let dispatcher: Rc<dyn KernelDispatcher> = Rc::new(dispatcher);
        ComposedNotebookRuntime {
            locator: Box::new(locator),
            cell_executor: Box::new(DispatcherCellExecutor(dispatcher.clone())),
            dispatcher,
        }
    }
}

#[async_trait(?Send)]
impl NotebookRuntime for ComposedNotebookRuntime {
    fn id(&self) -> &str {
        "composed"
    }

    fn locator(&self) -> &dyn Locator {
        &*self.locator
    }

    fn dispatcher(&self) -> &dyn KernelDispatcher {
        &*self.dispatcher
    }

    fn cell_executor(&self) -> &dyn NotebookCellExecutor {
        &*self.cell_executor
    }

    fn set_locator(&mut self, locator: Box<dyn Locator>) {
        self.locator = locator;
    }

    fn set_dispatcher(&mut self, dispatcher: Box<dyn KernelDispatcher>) {
        self.dispatcher = Rc::from(dispatcher);
        // the default executor follows the dispatcher
        self.cell_executor = Box::new(DispatcherCellExecutor(self.dispatcher.clone()));
    }

    fn set_cell_executor(&mut self, executor: Box<dyn NotebookCellExecutor>) {
        self.cell_executor = executor;
    }
}
