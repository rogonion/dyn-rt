//! Run-tree types: the run result (ADR 0011). The walker itself needs no
//! context — it is a dumb `locate → execute → posthandle` pipeline, so there
//! is no `RunContext`/budget in core; recursion budgets are adapter policy
//! inside the `PostHandler`.

use super::entity::EntityMap;
use super::entity::box_reflect;

/// The result of one run: an open entity with core keys `reference`,
/// `resolved_kernel`, and `artifacts` (the per-item result entities returned
/// by the `PostHandler`, in stream order).
#[derive(Debug, Clone, Default)]
pub struct RunResult(pub EntityMap);

impl RunResult {
    /// A fresh run result for `reference`, recording `resolved_kernel`.
    pub fn new(reference: EntityMap, resolved_kernel: EntityMap) -> Self {
        let mut result = EntityMap::new();
        result.insert("reference", box_reflect(reference));
        result.insert("resolved_kernel", box_reflect(resolved_kernel));
        result.insert("artifacts", box_reflect(Vec::<EntityMap>::new()));
        RunResult(result)
    }
}
