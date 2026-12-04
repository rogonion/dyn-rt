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

/// Reference routing keys: which source / dispatcher a reference or cell
/// targets (a polyglot runtime routes on these plus each port's `id()`).
pub const REF_SOURCE: &str = "source";
pub const REF_DISPATCHER: &str = "dispatcher";

/// Reference key: the scheme that says how the reference is resolved
/// (`"fn"`, `"cell"`, `"nb"`, …) — polyglot sources route on it.
pub const REF_SCHEME: &str = "scheme";

/// Scheme value: the reference carries the cell inline (`{"cell": {…}}`).
pub const SCHEME_CELL: &str = "cell";
/// Scheme value: an in-program fn reference (`{"fn": slug | <InlineHandler>}`).
pub const SCHEME_FN: &str = "fn";

/// Reference key: ordered source-id HINTS (`["cell-ref", "fn"]`). Optional;
/// absent means default routing. Copied into the cell as
/// `metadata.dynrt.sources`.
pub const REF_SOURCES: &str = "sources";

/// Reference key: the chosen contents-service `id()` (curated store lookup).
pub const REF_CONTENT: &str = "content";

/// Reference key: ordered contents-service-id HINTS (`["jsonpath", "fn"]`).
/// Optional; absent means default contents routing (with fallback to
/// sources). Copied into the cell as `metadata.dynrt.contents`.
pub const REF_CONTENTS: &str = "contents";

/// Reference key: ordered kernel-id HINTS (`["fn"]`). Optional; absent means
/// the cell's contract decides. Copied into the cell as `metadata.dynrt.kernels`.
pub const REF_KERNELS: &str = "kernels";

/// Standard descriptor entity keys — every source/dispatcher identifies
/// itself with an entity using these (dispatchers expose theirs via
/// `dynrt:dispatcher.descriptor` / `dynrt:dispatcher.kernels`).
pub const DESC_ID: &str = "id";
/// `"source"` | `"contents"` | `"kernel"` | `"dispatcher"`.
pub const DESC_KIND: &str = "kind";
/// Sources: the reference schemes they serve (e.g. `["file"]`).
pub const DESC_SCHEMES: &str = "schemes";
/// Kernels: the execution kinds they serve (e.g. `["callable"]`).
pub const DESC_CONTRACTS: &str = "contracts";
/// Kernels: the languages they execute (e.g. `["rust"]`).
pub const DESC_LANGUAGES: &str = "languages";

/// Reference key: ordered TAG hints (`["fn", "local"]`). Array order is
/// importance: the first tag matching a registered port's `descriptor().tags`
/// wins when no id hint matched. Copied into the cell as
/// `metadata.dynrt.tags`.
pub const REF_TAGS: &str = "tags";

/// Reference key: ordered CAPABILITY hints (`["registry"]`). Same semantics
/// as `tags`, matched against `descriptor().capabilities`. Copied into the
/// cell as `metadata.dynrt.capabilities`.
pub const REF_CAPABILITIES: &str = "capabilities";

/// Reference key: the language the reference targets (e.g. `"rust"`), matched
/// against a port descriptor's `languages`. Copied into the cell as
/// `metadata.dynrt.language`.
pub const REF_LANGUAGE: &str = "language";

/// Descriptor key: the tags a source/dispatcher declares (e.g. `["fn"]`).
pub const DESC_TAGS: &str = "tags";
/// Descriptor key: the capabilities a source/dispatcher declares (e.g.
/// `["registry"]` for a source that owns a fn registry).
pub const DESC_CAPABILITIES: &str = "capabilities";

/// Reference key: the fn slug to call (`{scheme:"fn", fn:"slug", args}`).
pub const REF_FN: &str = "fn";

/// Reference key: the args entity for the call.
pub const REF_ARGS: &str = "args";
