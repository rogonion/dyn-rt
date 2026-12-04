# dyn-rt v1 schema assets

JSON Schema (draft-04) definitions for the dyn-rt notebook extension vocabulary (ADR 0011) — the `metadata.dynrt` fragment, the reference shapes each `SourceService` serves, the port descriptor entity, and the hooks entity. These are **language-neutral assets shared by the Rust and TypeScript ports** (same as `libs/schemas/nbformat/v4/`): Rust adapters validate with the `jsonschema` crate (only in `src/adapters/`, behind features), the TS port will validate with a JS JSON-Schema validator (e.g. ajv in draft-04 mode).

Each schema file is **self-contained** (internal `#/definitions/...` refs only, no cross-file `$ref`s), so any validator can compile a single file standalone. Schemas are open (`additionalProperties: true`) for forward compatibility — consumers must ignore keys they do not know.

## Files

| File                                           | Root document                                                                     | Rust consts                                                                                              |
| ---------------------------------------------- | --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `dynrt.v1.schema.json`                         | the `metadata.dynrt` extension fragment                                           | `domain::nbformat::{DYNRT_CONTRACT, DYNRT_FN, DYNRT_ARGS, DYNRT_HOOK, DYNRT_KERNEL}`                     |
| `cell.dynrt.v1.schema.json`                    | an nbformat cell carrying `metadata.dynrt`                                        | `domain::nbformat::{CELL_TYPE, CELL_ID, CELL_SOURCE, CELL_METADATA, CELL_OUTPUTS, CELL_EXECUTION_COUNT}` |
| `reference.notebook-file-store.v1.schema.json` | `NotebookFileStoreSource` reference `{notebook, cell}` (id `notebook-file-store`) | `domain::nbformat::{REF_NOTEBOOK, REF_CELL}`, `adapters::keys::{REF_SOURCE, REF_DISPATCHER}`             |
| `reference.fn.v1.schema.json`                  | `FnSource` reference `{fn, args}` (id `fn`)                                       | `adapters::runtimes::{REF_FN, REF_ARGS}`                                                                 |
| `reference.path.v1.schema.json`                | jsonpath `ContentsService` reference `{path}` (id `jsonpath`)                     | `dyn_rt_jsonpath_notebook` `ComposedPathContentsService`                                                 |
| `descriptor.v1.schema.json`                    | the port descriptor entity every source/dispatcher exposes (`{id, kind, …}`)      | `adapters::keys::{DESC_ID, DESC_KIND, DESC_SCHEMES, DESC_CONTRACTS, DESC_LANGUAGES}`                     |
| `hooks.v1.schema.json`                         | the `dynrt:hooks` entity (`{begin?, output?, end?}`, each a callable cell)        | `adapters::hooks::{HOOKS_KEY, HOOK_BEGIN, HOOK_OUTPUT, HOOK_END}`                                        |

The adapter-side **context key vocabulary** (`dynrt:cell`, `dynrt:run`, `dynrt:dispatcher.descriptor|kernels|last_cell|cells|cell` — `adapters::keys::CTX_*`) is not a JSON document shape; it is documented there and in ADR 0011, not duplicated as a schema.

## Key semantics (summary)

- `metadata.dynrt.contract`: `"fn"` ⇒ callable (same-program, slug in `fn`, args in `args`); anything else ⇒ script (source text for a foreign runtime). Script vs callable semantics live purely in the dispatcher adapters.
- `metadata.dynrt.fn`: callable slug in the dispatcher's registry (unknown slug ⇒ `NotFound`).
- `metadata.dynrt.kernel`: routing hint from the author; `KernelDispatcher::prepare` overwrites it with the **resolved** kernel id (`Ok` from prepare = a kernel was found; `NotFound` = none serves this cell).
- `metadata.dynrt.hook`: adapter-set marker on hook cells (`begin`/`output`/`end`) so hook executions are distinguishable from real ones.
- References: `{notebook, cell}` for the notebook file store (relative `.ipynb` path — no scheme/absolute/`..`; `cell` = id string or 0-based index), `{fn, args}` for the fn source, `{path}` for the jsonpath contents service. Optional `source`/`sources`, `content`/`contents`, `dispatcher`/`kernels` keys route in polyglot compositions.
- Descriptor `kind`: `"source"` | `"contents"` | `"dispatcher"` (dispatchers answer `dynrt:dispatcher.descriptor` / `dynrt:dispatcher.kernels` in their context). A `"contents"` service curates references and proxies fetch-by-reference to the sources (ADR 0011 amendment 18); its cells are stamped with `metadata.dynrt.content` (the resolved contents id), just as source-fetched cells get `metadata.dynrt.source`.

## Examples

`examples/` holds one valid instance per schema plus one invalid one (`invalid.descriptor.kind.json`, for negative tests), and `notebook.extended.v1.ipynb` — a FULL nbformat v4 notebook showcasing the extension end to end: a markdown cell, a script cell with a `kernel` hint and a stream output, a script cell whose `execute_result` carries the `application/vnd.dynrt.directive+json` invoke directive, callable cells (`contract: "fn"` + `fn` + `args`) with rich outputs, and notebook-level `metadata.dynrt.runtime` routing (`{source, dispatcher}`). The Rust test suite (`tests/adapters/nbformat.rs` in `libs/rust/notebook-runtime/core`) validates every example against its schema through the same `jsonschema` stack the file boundary uses — the full notebook is checked against the official nbformat v4 schema, each of its cells against `cell.dynrt.v1`, and each `metadata.dynrt` fragment against `dynrt.v1`.

## Versioning

Assets are versioned by directory (`v1/`, …). Breaking changes get a new directory; additive changes may extend the same version since the schemas are open. Upstream provenance files (`.source`) are used for vendored spec files (see `nbformat/v4/`); these dyn-rt schemas are authored in this repo (ADR 0011).
