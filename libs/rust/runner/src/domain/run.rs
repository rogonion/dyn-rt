//! Run-tree types: context, budget, post actions, run results (ADR 0011).

use std::sync::atomic::{AtomicUsize, Ordering};

use dyn_rt_reflect::Reflect;

use super::entity::EntityMap;
use super::entity::box_reflect;

/// Default maximum recursion depth for `invoke` actions (a hint; adapters may
/// enforce more).
pub const DEFAULT_MAX_DEPTH: usize = 64;

/// Budget hints for a run tree. `max_depth` is enforced by the reference
/// walker; `max_items`/`wall_ms` are hints adapters may enforce best-effort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunBudget {
    pub max_depth: usize,
    pub max_items: Option<usize>,
    pub wall_ms: Option<u64>,
}

impl Default for RunBudget {
    fn default() -> Self {
        RunBudget {
            max_depth: DEFAULT_MAX_DEPTH,
            max_items: None,
            wall_ms: None,
        }
    }
}

/// Threading context through a run tree.
#[derive(Debug, Clone)]
pub struct RunContext {
    pub run_id: String,
    /// Current recursion depth (dynamic guard against cycles).
    pub depth: usize,
    pub budget: RunBudget,
    /// Opaque scratch for the post handler — an open entity, NOT JSON-limited.
    pub vars: EntityMap,
}

static RUN_COUNTER: AtomicUsize = AtomicUsize::new(0);

impl RunContext {
    /// A fresh root context.
    pub fn root() -> Self {
        let n = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
        RunContext {
            run_id: format!("run-{n}"),
            depth: 0,
            budget: RunBudget::default(),
            vars: EntityMap::new(),
        }
    }

    /// The context for a child (invoked) run: same id, depth + 1.
    pub fn child(&self) -> Self {
        RunContext {
            run_id: self.run_id.clone(),
            depth: self.depth + 1,
            budget: self.budget.clone(),
            vars: self.vars.clone(),
        }
    }
}

/// A post action: an OPEN map. Core vocabulary only — custom kinds/keys pass
/// through untouched, never errors.
///
/// Core kinds: `emit` (append artifact to the current run result), `invoke`
/// (the ONLY action the base walker executes — recursion via `run()`,
/// depth-guarded), `stop` (halt this run).
pub type PostAction = EntityMap;

impl PostAction {
    pub fn kind(&self) -> Option<&str> {
        self.get_str("kind")
    }

    /// `{ "kind": "emit", "item": <entity> }`
    pub fn emit(item: EntityMap) -> Self {
        let mut action = EntityMap::new();
        action.insert("kind", box_reflect("emit".to_string()));
        action.insert("item", box_reflect(item));
        action
    }

    /// `{ "kind": "invoke", "reference": <entity>, "args": <entity> }`
    pub fn invoke(reference: EntityMap, args: EntityMap) -> Self {
        let mut action = EntityMap::new();
        action.insert("kind", box_reflect("invoke".to_string()));
        action.insert("reference", box_reflect(reference));
        action.insert("args", box_reflect(args));
        action
    }

    /// `{ "kind": "stop" }`
    pub fn stop() -> Self {
        let mut action = EntityMap::new();
        action.insert("kind", box_reflect("stop".to_string()));
        action
    }
}

/// The result of one run: an open entity with core keys `reference`,
/// `artifacts`, `children`, `guard_notes`, `resolved_kernel`.
#[derive(Debug, Clone, Default)]
pub struct RunResult(pub EntityMap);

impl RunResult {
    /// A fresh run result for `reference`, recording `resolved_kernel`.
    pub fn new(reference: EntityMap, resolved_kernel: EntityMap) -> Self {
        let mut result = EntityMap::new();
        result.insert("reference", box_reflect(reference));
        result.insert("artifacts", box_reflect(Vec::<EntityMap>::new()));
        result.insert("children", box_reflect(Vec::<EntityMap>::new()));
        result.insert("guard_notes", box_reflect(Vec::<String>::new()));
        result.insert("resolved_kernel", box_reflect(resolved_kernel));
        RunResult(result)
    }

    pub fn guard_notes(&self) -> Option<&dyn Reflect> {
        self.0.get("guard_notes")
    }

    /// Append a guard note (e.g. a tripped depth budget), never a panic.
    pub fn add_guard_note(&mut self, note: String) {
        if let Some(notes) = self.0.get_mut("guard_notes") {
            if let Some(seq) = dyn_rt_reflect::as_sequence_mut(notes) {
                let _ = seq.reflect_push(box_reflect(note));
            }
        }
    }
}
