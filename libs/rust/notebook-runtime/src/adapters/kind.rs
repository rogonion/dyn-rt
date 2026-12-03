//! The execution-kind vocabulary (ADR 0011) — adapter-side, NOT domain: the
//! core NotebookRuntime never reads it. The kind is data in the cell
//! (`metadata.dynrt.contract`); adapters dispatch on it inside
//! `Kernel::execute` and use the variant names when reporting
//! `unsupported_signature`.

use crate::domain::EntityMap;
use crate::domain::nbformat::{CELL_METADATA, DYNRT_CONTRACT, DYNRT_METADATA};

/// The execution kind of a cell: `"fn"` ⇒ [`ExecutionKind::Callable`],
/// anything else ⇒ [`ExecutionKind::Script`].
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
