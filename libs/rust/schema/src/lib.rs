//! dyn-rt schema module (ADR 0014): the schema is no longer an entity tree —
//! it is **converter and validator registries keyed by JSONPath**, executed
//! through path-notebook's notebook runtime.
//!
//! Layers per ADR 0002/0007:
//! - `domain/ports` — the ports: `SchemaProvider` (supplies the validator and
//!   converter registries — both `PathNotebookRegistry` path-notebook
//!   registries of locator references) and `SchemaRuntime` (brings provider +
//!   execution together: `validate_at` / `convert_at` per concrete path, with
//!   default methods on the port). Registry matching is closest-first by path
//!   score (exact > wildcard > descent > root-level), with the EXPLICIT
//!   default slot tried last when `include_default` is set; `try_all` walks
//!   down to lesser matches when a conversion fails.
//! - `application` — the default converter/validator implementations over
//!   pure `TypeInfo` (`convert_by_type_info` / `validate_by_type_info`, the
//!   fallback when no registry entry matches) and the tree walks
//!   (`validate_tree` / `convert_tree`): a static recursive walk over
//!   collection kinds that invokes the registry step at each concrete path.
//! - `adapters` — `composed` (`ComposedSchemaRuntime`, incl. the in-process
//!   `with_fn_kernel` wiring) and `deser` (text formats, feature `deser` — the
//!   only place serde may be imported).

pub mod adapters;
pub mod application;
pub mod domain;
pub mod error;

pub use application::*;
pub use domain::*;
pub use error::SchemaError;
