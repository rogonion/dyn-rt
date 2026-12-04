# ADR 0012 — path module: `PathRegistry` port + `LineageIndex` port

- Status: accepted
- Date: 2026-11-28
- Amends: ADR 0002 (layering), ADR 0005 (explicit logic), ADR 0007 (module org), ADR 0009 (test org)

## Context

The path module parsed JSONPaths into a canonical AST but had no registry.
Consumers being designed (schema converter/validator registries, the
path-notebook module, a future signal/reactivity graph) all need "register
this handler at this path pattern, then find the best/related entries for a
concrete path" — and they need it cross-language (Rust + TS ports must agree
byte-for-byte).

## Decision

- **`PathRegistry<V>` is a PORT** in `src/domain/registry.rs` (generic over the
  payload `V`, default `()`): `set` (with `SetMode::{FailIfExists, Override}` —
  a canonical path owned by a different name is always an error), `get`,
  `find_canonical`, `remove`, `len`, `iter`, `names`, and `lineage()`. Iteration
  (`iter`/`names`) follows **insertion order** — the defined ordering so Rust
  and TS output is byte-identical (NOT a BTreeMap). The default adapter is
  `adapters::composed_registry::JsonPathRegistry<V, L>` — entries and index
  as separate structures, `with_index` for a custom `LineageIndex`; a merged
  adapter (entries at index leaves) is equally valid, hence port-not-struct.
  Registration use case: `application::registry::register_path(tokenizer,
&mut dyn PathRegistry<V>, name, path_str, value, mode)` (parse + canonicalize
  - set; validity errors surface at registration).
- **`LineageIndex` is a PORT** in `src/domain/lineage.rs`, kept in sync by the
  registry implementation via notification hooks `on_set`/`on_remove` — this is
  what lets an adapter cache/optimize the family tree at scale (e.g. a descent
  subsequence index so `$..book` joins the lineage of `$.store.book[0].price`).
  Query methods return entry NAMES (resolve via `PathRegistry::get`), nearest
  first: `self_entry`/`ancestors`/`descendants`/`parent`/`children`/`relatives`/
  `find(pattern, &FindConfig{direction: Up|Down|Both, include_self, max_depth})`,
  plus `matching(concrete_path) -> Vec<MatchHit>` (score-ordered best first) and
  the `tree()`/`linear()` snapshots. Default adapter: `TrieLineageIndex`.
- **Scoring** (`score_pattern` + `ScoreFields`, kind-aware: an `Index` pattern
  never matches a `Key`, a `Wildcard` matches both): tiers exact(0) < wildcard(1)
  < descent(2) < root-level(3), then more literals, fewer wildcards, longer
  pattern. Patterns WITHOUT recursive descent must prefix-match the concrete
  path segment by segment; patterns WITH descent (`$..book..price`) match when
  their flattened selectors appear as a kind-aware SUBSEQUENCE of the concrete
  path — so `$..price` matches `$.store.book[0].price` in `matching()`. Tier 3 (root-level `$`, `$[*]`, `$.*`) is plain SPECIFICITY — those
  patterns match every path, so they rank last. It is deliberately NOT called a
  "default" and carries no default semantics: `$` is the root object, a real
  path. A default is always the consumer's explicit choice (a dedicated slot /
  flag — see ADR 0013), never inferred from `$` or `*`. `MatchHit` carries the
  core `score` fields plus an open `extend: EntityMap` for adapter-plugged
  scoring metadata.
- **The registry itself does no scoring and no lineage** — it only maintains
  the ordered entries; all family/score logic lives behind the `LineageIndex`
  port. Path parsing stays separate (`domain/parse.rs` +
  `application/parse.rs` + `adapters/regex_tokenizer.rs`).

## Consequences

- Consumers (path-notebook, schema registries, signal graph) depend on the two
  ports and can swap the index (e.g. a cached tree) without touching the
  registry.
- Cross-language parity is by mirroring the same case tables (ADR 0004), with
  insertion order as the defined iteration order.

## Amendment (2.0 line) — the module is renamed `jsonpath` (`dyn-rt-jsonpath`)

The crate/folder move from `libs/rust/path` to `libs/rust/jsonpath` and the crate is renamed `dyn-rt-jsonpath`; the facade feature `path` is now `jsonpath` (`dyn_rt::jsonpath`). "path" alone was not descriptive next to "jsonpath" (ADR 0011 amendment 14 made the same call for path-notebook → jsonpath-notebook). Type names (`PathRegistry`, `PathEntry`, `RecursiveDescentSegments`, `parse_path`, …) are unchanged — only the module identity. The TS port keeps `path` until its 2.0 mirror lands.

## Amendment — `ComposedPathRegistry` renamed `JsonPathRegistry`

The default `PathRegistry` adapter drops the `Composed*` qualifier: `ComposedPathRegistry` → `JsonPathRegistry` (file `adapters/composed_registry.rs` → `adapters/jsonpath_registry.rs`, tests mirror; the port trait stays `PathRegistry<V>`). See ADR 0011 amendment 21 for the full rename map.
