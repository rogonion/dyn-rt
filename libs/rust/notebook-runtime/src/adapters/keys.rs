//! Standardized ADAPTER-side key registry (ADR 0011): the shared vocabulary
//! for context keys and hook keys. Domain keeps only its own wire-contract
//! keys (see `domain::nbformat`); these keys are answered by kernel/host
//! adapters, never by the core. Consts only — adapters never
//! re-invent the spelling. The reserved `dynrt:` prefix marks framework
//! lineage keys so they can never collide with host capability keys.

/// Reserved framework prefix for context keys.
pub const CTX_DYNRT: &str = "dynrt:";

/// Current cell entity — answered by the kernel adapter's per-cell context.
pub const CTX_CELL: &str = "dynrt:cell";

/// Run info entity (`{run_id, depth}`) — answered by the kernel adapter
/// (run metadata is adapter/kernel responsibility, not the runtime's).
pub const CTX_RUN: &str = "dynrt:run";

/// Hooks entity (`{begin?, output?, end?}`, each a callable-kind cell) —
/// provided by the kernel/host context; the kernel adapter reads it and executes the
/// hook cells through the kernel around `execute`.
pub const CTX_HOOKS: &str = "dynrt:hooks";

/// This kernel's descriptor entity — answered by the kernel adapter.
pub const CTX_KERNEL_DESCRIPTOR: &str = "dynrt:kernel.descriptor";

/// The kernels available in this registry, as a sequence of slugs — answered
/// by the kernel adapter (introspection without a cell).
pub const CTX_KERNEL_KERNELS: &str = "dynrt:kernel.kernels";

/// The last cell this kernel executed in the current run — kernel adapter.
pub const CTX_KERNEL_LAST_CELL: &str = "dynrt:kernel.last_cell";

/// Every cell executed so far in this run, as a sequence — kernel adapter.
pub const CTX_KERNEL_CELLS: &str = "dynrt:kernel.cells";

/// One previous cell, selected via `args` (`{"id": "…"}` or `{"index": n}`) —
/// kernel adapter.
pub const CTX_KERNEL_CELL: &str = "dynrt:kernel.cell";

/// Reserved hook keys inside the `dynrt:hooks` entity: called once before
/// execution (no input), once per result with `args.input` = the result, and
/// once after (no input).
pub const HOOK_BEGIN: &str = "begin";
pub const HOOK_OUTPUT: &str = "output";
pub const HOOK_END: &str = "end";

/// Reference routing keys: which locator / kernel a reference or cell targets
/// (a polyglot runtime routes on these plus each port's `id()`).
pub const REF_LOCATOR: &str = "locator";
pub const REF_KERNEL: &str = "kernel";

/// Standard descriptor entity keys — every locator/kernel identifies itself
/// with an entity using these (kernels expose theirs via
/// `dynrt:kernel.descriptor` / `dynrt:kernel.kernels`).
pub const DESC_ID: &str = "id";
/// `"locator"` | `"kernel"`.
pub const DESC_KIND: &str = "kind";
/// Locators: the reference schemes they serve (e.g. `["file"]`).
pub const DESC_SCHEMES: &str = "schemes";
/// Kernels: the execution kinds they serve (e.g. `["callable"]`).
pub const DESC_CONTRACTS: &str = "contracts";
/// Kernels: the languages they execute (e.g. `["rust"]`).
pub const DESC_LANGUAGES: &str = "languages";
