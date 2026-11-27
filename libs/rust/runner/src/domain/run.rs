//! Run dispatch types (ADR 0011): the execution-kind enum and the run info.
//! The runner core needs no context object of its own — it is a dumb
//! `locate → next_context → execute` pipeline over ONE cell; lineage and
//! budgets are adapter policy surfaced through the context (`dynrt:*` keys).

use std::sync::atomic::{AtomicU64, Ordering};

use super::entity::{EntityMap, box_reflect};
use super::nbformat::{CELL_METADATA, DYNRT_CONTRACT, DYNRT_METADATA};

/// The execution kind of a cell — data in the cell, not a port method. Read
/// from `metadata.dynrt.contract` (`"fn"` ⇒ [`ExecutionKind::Callable`],
/// anything else ⇒ [`ExecutionKind::Script`]); locators/adapters may set it
/// per their loader rules. The variant names are the vocabulary adapters use
/// when reporting `unsupported_signature`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionKind {
    /// Foreign context: the cell's source is code text executed in a runtime
    /// different from the host program.
    Script,
    /// Same program: the cell's source is empty; `metadata.dynrt` defines a
    /// `fn` slug and `args`.
    Callable,
}

impl ExecutionKind {
    /// The execution kind a cell asks for.
    pub fn of(cell: &EntityMap) -> Self {
        let contract = cell
            .get(CELL_METADATA)
            .and_then(|metadata| metadata.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|metadata| metadata.get(DYNRT_METADATA))
            .and_then(|dynrt| dynrt.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|dynrt| dynrt.get_str(DYNRT_CONTRACT));
        match contract {
            Some("fn") => ExecutionKind::Callable,
            _ => ExecutionKind::Script,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionKind::Script => "script",
            ExecutionKind::Callable => "callable",
        }
    }
}

/// Run info, exposed to hooks and cells under the `dynrt:run` context key.
pub struct RunInfo {
    pub run_id: String,
    pub depth: u32,
}

impl RunInfo {
    /// A fresh run: unique id, depth 0 (the runner executes a single cell;
    /// adapters driving a DAG underneath track their own depth).
    pub fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        RunInfo {
            run_id: format!("run-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            depth: 0,
        }
    }

    pub fn to_entity(&self) -> EntityMap {
        let mut entity = EntityMap::new();
        entity.insert("run_id", box_reflect(self.run_id.clone()));
        entity.insert("depth", box_reflect(self.depth as i64));
        entity
    }
}

impl Default for RunInfo {
    fn default() -> Self {
        Self::new()
    }
}
