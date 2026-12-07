//! reference-router-kernel domain, kernel subdomain (ADR 0018/0019): the
//! lookup model and the [`ReferenceProvider`] port. A routed code cell carries
//! two tagged snippets:
//!
//! ```toml
//! # dynrt.reference-router-kernel.lookup — the ONLY snippet the router reads
//! reference_db_type = "jsonpath"   # optional when the kernel has a default db
//! op = "run"                       # optional: "resolve" (default) | "run"
//! ```
//!
//! The router then hands the ENTIRE raw cell markdown to the selected
//! provider (like the md-router-kernel hands raw code to downstream kernels).
//! The provider recognizes its OWN tags in that code, e.g. the jsonpath
//! provider (dyn-rt-jsonpath-reference-provider):
//!
//! ```toml
//! # dynrt.jsonpath-reference-provider.lookup — provider's own tag
//! key = "$.refs.add"
//! ```
//!
//! Provider tags are namespaced under the PROVIDER's own name, not under
//! `dynrt.reference-router-kernel.lookup.*`: the router owns only the
//! `reference-router-kernel.lookup` snippet itself, because a db_type label
//! (e.g. `jsonpath`) is just a key format that different providers can serve
//! in different contexts.
//!
//! The router resolves the reference and, for `op = "run"`, re-routes the
//! referenced code/cell to a kernel through the server's `KernelRouter`.

use dyn_rt_reflect::EntityMap;

use crate::error::ReferenceRouterError;

/// The lookup snippet key: `dynrt.reference-router-kernel.lookup` — the only
/// directive the router itself reads (for `reference_db_type` and `op`).
pub const LOOKUP_KEY: &str = "reference-router-kernel.lookup";

/// `op = "resolve"` — return the reference itself.
pub const OP_RESOLVE: &str = "resolve";

/// `op = "run"` — re-route the referenced code/cell to its kernel.
pub const OP_RUN: &str = "run";

/// A resolved reference: wire-safe (strings only). Either inline `code`, or
/// `notebook` + `cell_id` (resolved through the server's contents service).
#[derive(Debug, Clone, Default)]
pub struct Reference {
    /// The kernelspec the referenced code/cell should run on.
    pub kernel: Option<String>,
    /// Inline code to execute (form A).
    pub code: Option<String>,
    /// Notebook path (form B).
    pub notebook: Option<String>,
    /// Cell id within the notebook (form B).
    pub cell_id: Option<String>,
    /// Free-form extra props.
    pub props: EntityMap,
}

impl Reference {
    /// Renders the reference as an EntityMap (for execute_result / tests).
    pub fn to_map(&self) -> EntityMap {
        let mut map = self.props.clone();
        if let Some(kernel) = &self.kernel {
            map.insert("kernel", dyn_rt_reflect::box_reflect(kernel.clone()));
        }
        if let Some(code) = &self.code {
            map.insert("code", dyn_rt_reflect::box_reflect(code.clone()));
        }
        if let Some(notebook) = &self.notebook {
            map.insert("notebook", dyn_rt_reflect::box_reflect(notebook.clone()));
        }
        if let Some(cell_id) = &self.cell_id {
            map.insert("cell_id", dyn_rt_reflect::box_reflect(cell_id.clone()));
        }
        map
    }
}

/// The parsed router-level lookup fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LookupSpec {
    /// The provider db type (None = use the kernel's default db).
    pub db_type: Option<String>,
    /// resolve (default) or run.
    pub op: String,
}

/// PORT: one searchable reference database, selected by `reference_db_type`.
/// Implementations live in their own crates (jsonpath first, kafka/SQL/…
/// later). `find` receives the ENTIRE RAW cell markdown — the provider
/// recognizes its own directive tags in it and parses its own grammar; the
/// router never looks at provider-level content.
pub trait ReferenceProvider {
    /// The db type this provider answers to (e.g. `jsonpath`).
    fn db_type(&self) -> &str;

    /// Resolves within the raw cell `code` to a reference, if any matches.
    fn find(&self, code: &str) -> Result<Option<Reference>, ReferenceRouterError>;
}
