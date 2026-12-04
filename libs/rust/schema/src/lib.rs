//! dyn-rt schema module (ADR 0014): the schema is no longer an entity tree —
//! it is **converter and validator registries keyed by JSONPath**, executed
//! through jsonpath-notebook's notebook runtime.
//!
//! Layers per ADR 0002/0007, the domain organized BY PORT:
//! - `domain/`: `reference` — the shared entry contract (`entry_args` /
//!   `result_value`, the options + outcome types); `provider` — the
//!   `SchemaProvider` port (supplies the two registries, both
//!   `PathNotebookRegistry` jsonpath-notebook registries of locator references);
//!   `runtime` — the `SchemaRuntime` port (brings provider + execution
//!   together: `validate_at` / `convert_at` per concrete path, with default
//!   methods on the port); `error` — the module's `SchemaError`. Registry
//!   matching is closest-first by path score (exact > wildcard > descent >
//!   root-level), with the EXPLICIT default slot tried last when
//!   `include_default` is set; `try_all` walks down to lesser matches when a
//!   conversion fails.
//! - `application/` — the default converter/validator implementations over
//!   pure `TypeInfo` (`convert_by_type_info` / `validate_by_type_info`, the
//!   fallback when no registry entry matches) and the tree walks
//!   (`validate_tree` / `convert_tree`): a static recursive walk over
//!   collection kinds that invokes the registry step at each concrete path.
//! - `adapters/`, by the port they implement: `runtime/` — `composed`
//!   (`ComposedSchemaProvider` / `ComposedSchemaRuntime`, incl. the in-process
//!   `with_fn_kernel` wiring); `deser.rs` (feature `deser` — text formats, the
//!   only place serde may be imported).

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::*;
pub use domain::*;
