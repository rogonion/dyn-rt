//! Standardized ADAPTER-side key registry (ADR 0011): the shared vocabulary
//! for context keys and hook keys. Domain keeps only its own wire-contract
//! keys (see `domain::nbformat`); these keys are answered by dispatcher/host
//! adapters, never by the core. Consts only — adapters never
//! re-invent the spelling. The reserved `dynrt:` prefix marks framework
//! lineage keys so they can never collide with host capability keys.

/// Reserved framework prefix for context keys.
pub const CTX_DYNRT: &str = "dynrt:";

/// Current cell entity — answered by the kernel adapter's per-cell context.
pub const CTX_CELL: &str = "dynrt:cell";

/// Run info entity (`{run_id, depth}`) — answered by the kernel adapter
/// (run metadata is adapter/dispatcher responsibility, not the runtime's).
pub const CTX_RUN: &str = "dynrt:run";

/// Hooks entity (`{begin?, output?, end?}`, each a callable-kind cell) —
/// provided by the kernel/host context; the kernel adapter reads it and executes the
/// hook cells through the kernel around `execute`.
pub const CTX_HOOKS: &str = "dynrt:hooks";

/// This dispatcher's descriptor entity — answered by the dispatcher adapter.
pub const CTX_DISPATCHER_DESCRIPTOR: &str = "dynrt:dispatcher.descriptor";

/// The concrete kernels available in this dispatcher's registry, as a
/// sequence of descriptor entities — answered by the dispatcher adapter
/// (introspection without a cell).
pub const CTX_DISPATCHER_KERNELS: &str = "dynrt:dispatcher.kernels";

/// The last cell this dispatcher executed in the current run — dispatcher adapter.
pub const CTX_DISPATCHER_LAST_CELL: &str = "dynrt:dispatcher.last_cell";

/// Every cell executed so far in this run, as a sequence — dispatcher adapter.
pub const CTX_DISPATCHER_CELLS: &str = "dynrt:dispatcher.cells";

/// One previous cell, selected via `args` (`{"id": "…"}` or `{"index": n}`) —
/// dispatcher adapter.
pub const CTX_DISPATCHER_CELL: &str = "dynrt:dispatcher.cell";

/// Reserved hook keys inside the `dynrt:hooks` entity: called once before
/// execution (no input), once per result with `args.input` = the result, and
/// once after (no input).
pub const HOOK_BEGIN: &str = "begin";
pub const HOOK_OUTPUT: &str = "output";
pub const HOOK_END: &str = "end";

/// Reference routing keys: which locator / dispatcher a reference or cell
/// targets (a polyglot runtime routes on these plus each port's `id()`).
pub const REF_LOCATOR: &str = "locator";
pub const REF_DISPATCHER: &str = "dispatcher";

/// Reference key: the scheme that says how the reference is resolved
/// (`"fn"`, `"cell"`, `"nb"`, …) — polyglot locators route on it.
pub const REF_SCHEME: &str = "scheme";

/// Scheme value: the reference carries the cell inline (`{"cell": {…}}`).
pub const SCHEME_CELL: &str = "cell";
/// Scheme value: an in-program fn reference (`{"fn": slug | <InlineHandler>}`).
pub const SCHEME_FN: &str = "fn";

/// Reference key: ordered locator-id HINTS (`["cell-ref", "fn"]`). Optional;
/// absent means default routing. Copied into the cell as
/// `metadata.dynrt.locators`.
pub const REF_LOCATORS: &str = "locators";

/// Reference key: ordered kernel-id HINTS (`["fn"]`). Optional; absent means
/// the cell's contract decides. Copied into the cell as `metadata.dynrt.kernels`.
pub const REF_KERNELS: &str = "kernels";

/// Standard descriptor entity keys — every locator/dispatcher identifies
/// itself with an entity using these (dispatchers expose theirs via
/// `dynrt:dispatcher.descriptor` / `dynrt:dispatcher.kernels`).
pub const DESC_ID: &str = "id";
/// `"locator"` | `"dispatcher"`.
pub const DESC_KIND: &str = "kind";
/// Locators: the reference schemes they serve (e.g. `["file"]`).
pub const DESC_SCHEMES: &str = "schemes";
/// Kernels: the execution kinds they serve (e.g. `["callable"]`).
pub const DESC_CONTRACTS: &str = "contracts";
/// Kernels: the languages they execute (e.g. `["rust"]`).
pub const DESC_LANGUAGES: &str = "languages";
