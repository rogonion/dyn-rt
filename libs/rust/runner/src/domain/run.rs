//! Run dispatch types (ADR 0011): the execution-kind enum and the run
//! output. The runner core needs no context object — it is a dumb
//! `locate → dispatch → call the model` pipeline; budgets/history are
//! adapter policy inside the kernel implementations.

use super::entity::EntityMap;
use super::ports::KernelExecution;

/// The execution kind of a resolved cell — the variants are literally the
/// names of the [`Kernel`](super::ports::Kernel) model methods. Read from
/// the cell's `entry.contract` (`"fn"` ⇒ [`ExecutionKind::Callable`], anything
/// else ⇒ [`ExecutionKind::Script`]); locators set `entry` per their loader
/// rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionKind {
    /// Foreign context: the cell's source is code text executed in a runtime
    /// different from the host program. Kernel model method: `script`.
    Script,
    /// Same program: the cell's source is empty; metadata defines a function
    /// id/slug and expected args. Kernel model method: `callable`.
    Callable,
}

impl ExecutionKind {
    /// The execution kind a resolved cell asks for.
    pub fn of(cell: &EntityMap) -> Self {
        let contract = cell
            .get("entry")
            .and_then(|entry| entry.reflect_as_any().downcast_ref::<EntityMap>())
            .and_then(|entry| entry.get_str("contract"));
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

/// What one `Runner::run` call produced, per execution kind.
pub enum RunOutput {
    /// `script` model: the kernel that ran plus its output stream, and the
    /// entities the `output` hook returned (empty when no hook was given —
    /// then the stream is left for the caller to drain).
    Stream(KernelExecution, Vec<EntityMap>),
    /// `callable` model: the result entity returned by the callable (possibly
    /// transformed by the `output` hook).
    Result(EntityMap),
}
