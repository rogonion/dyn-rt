//! The CHANNEL vocabulary (ADR 0011 amendment 10): streaming output events.
//!
//! The one-cell pipeline (`locate → execute → report`) returns a single
//! result entity. Streaming layers on top as EVENTS: an [`OutputEvent`] per
//! output, delivered through an [`EventSink`]. This is the channel semantics
//! kept from the jupyter arc WITHOUT the wire framing — one logical channel
//! per execution; a wrapper server can later map these events onto iopub
//! frames one-to-one.
//!
//! Every port gets a PROVIDED method that streams trivially (run the plain
//! call, emit one `Result` event) — see `KernelDispatcher::execute_events`,
//! `NotebookCellExecutor::execute_cell_events`, `NotebookRuntime::run_events`.
//! Adapters that can really stream (e.g. the fn kernel emitting a handler's
//! `outputs` array) override the provided method.

use dyn_rt_reflect::EntityMap;

/// One output event of a cell execution (the iopub/shell split of the wire
/// protocol, flattened: streams and errors are outputs, the final entity is
/// the result/reply).
#[derive(Debug, Clone)]
pub enum OutputEvent {
    /// A stream output (`stdout`/`stderr`): `name` + `text`.
    Stream { name: String, text: String },
    /// A result output: the `data` entity of an `execute_result`, or the
    /// final result entity of the whole cell.
    Result { data: EntityMap },
    /// An error output.
    Error { ename: String, evalue: String },
}

/// Where output events go. Sync on purpose: in-program sinks just record or
/// broadcast; a server wrapper can forward synchronously into its own
/// broadcast. Blanket-implemented for closures (`Rc<dyn Fn(OutputEvent)>`).
pub trait EventSink {
    fn emit(&self, event: OutputEvent);
}

impl<F: Fn(OutputEvent)> EventSink for F {
    fn emit(&self, event: OutputEvent) {
        self(event)
    }
}
