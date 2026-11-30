//! dyn-rt — the dynamic runtime library (Rust port).
//!
//! dyn-rt is a dynamic layer over a language's own data types (built-ins and
//! user-defined structs/classes), explored and manipulated at any tree depth
//! via JSONPath-style paths, reflection, and schemas. There is no built-in
//! JSON value model: JSON values are `serde_json::Value` through reflect's
//! `serde-json` adapter (feature `serde-json`), and dynamic maps are
//! `EntityMap` (ADR 0016 overrules ADR 0010).
//!
//! One crate, one module per context/feature so dependents only build what
//! they use (ADR 0003). Module layout per ADR 0007:
//!
//! - `path` (feature `path`, in default): JSONPath parsing/resolution over
//!   any reflected tree.
//! - `schema` (feature `schema`, in default): schemas over reflected data.
//! - `manipulation` (feature `manipulation`, in default): `DynObject` +
//!   get/set/delete/for_each at a JSONPath.
//! - `reflect` (feature `reflect`, in default): general-purpose runtime
//!   reflection — usable independently of the rest.
//! - `metadatamodel`: metadata model on top of the dynamic layer.
//! - `notebook-runtime` (feature `notebook-runtime`, opt-in): the execution
//!   runtime for nbformat notebooks — the `NotebookRuntime` provider port
//!   over `Locator` / `KernelDispatcher` / `NotebookCellExecutor` plus
//!   adapters (`FnRuntime`, `NotebookFileStoreLocator`, testkit,
//!   `ComposedNotebookRuntime`); `notebook-runtime-file-store` adds the
//!   `.ipynb` locator + official nbformat v4 schema validation (ADR 0011).

#[cfg(feature = "reflect")]
pub mod reflect {
    //! General-purpose runtime reflection (the go-`reflect` analogue).
    pub use dyn_rt_reflect::*;
}

#[cfg(feature = "path")]
pub mod path {
    //! JSONPath over any reflected tree: AST (domain), parse use cases
    //! (application), regex tokenizer (adapters).
    pub use dyn_rt_path::adapters::{ComposedPathRegistry, RegexPathTokenizer, TrieLineageIndex};
    pub use dyn_rt_path::application::{parse::*, registry::*};
    pub use dyn_rt_path::domain::*;
    // AST constructor macros (for writing path tables, e.g. in tests)
    pub use dyn_rt_path::{
        json_path_index_selector_segment, json_path_key_selector_segment, json_path_root_segment,
        json_path_slice_selector_segment, json_path_union_selector_segment,
        json_path_wildcard_segment, new_recursive_descent_segment, new_recursive_descent_segments,
    };

    /// Parse a JSONPath string into its deconstructed AST, using the
    /// default regex tokenizer.
    ///
    /// Example: `$.store.book[0].title`
    pub fn parse(path: &str) -> RecursiveDescentSegments {
        parse_path(&RegexPathTokenizer, path)
    }
}

#[cfg(feature = "schema")]
pub mod schema {
    //! The schema module (ADR 0014): converter/validator registries keyed by
    //! JSONPath (ports over path-notebook), a schema runtime that executes
    //! them (`validate_at`/`convert_at`), the default TypeInfo converter/
    //! validator + tree walks (application), and the composed + deser
    //! adapters.
    pub use dyn_rt_schema::adapters::*;
    pub use dyn_rt_schema::application::*;
    pub use dyn_rt_schema::domain::*;
    pub use dyn_rt_schema::error::SchemaError;
}

#[cfg(feature = "manipulation")]
pub mod manipulation {
    //! Dynamic manipulation of reflected data: `DynObject` (the entrypoint
    //! wrapper) plus get / set / delete / for_each at a JSONPath (domain
    //! cursor, application use cases, string-path adapters).
    pub use dyn_rt_manipulation::adapters::*;
    pub use dyn_rt_manipulation::application::*;
    pub use dyn_rt_manipulation::domain::*;
    pub use dyn_rt_manipulation::error::ManipulationError;
}

#[cfg(feature = "metadatamodel")]
pub mod metadatamodel {
    //! Metadata model on top of the dynamic layer: one submodule per
    //! subdomain (core, fieldcolumns, database, filter, iter, flattener,
    //! unflattener, groupindex), each with domain/application/adapters.
    pub use dyn_rt_metadatamodel::core;
    pub use dyn_rt_metadatamodel::database;
    pub use dyn_rt_metadatamodel::error::MetadatamodelError;
    pub use dyn_rt_metadatamodel::fieldcolumns;
    pub use dyn_rt_metadatamodel::filter;
    pub use dyn_rt_metadatamodel::flattener;
    pub use dyn_rt_metadatamodel::groupindex;
    pub use dyn_rt_metadatamodel::iter;
    pub use dyn_rt_metadatamodel::unflattener;
}

#[cfg(feature = "notebook-runtime")]
pub mod notebook_runtime {
    //! The notebook-runtime module (ADR 0011): the execution runtime for
    //! nbformat notebooks over the dynamic layer. Domain ports (`Locator`,
    //! `KernelDispatcher`, `Context`, `NotebookCellExecutor`, and the
    //! `NotebookRuntime` provider port) plus adapters organized by port
    //! (`locators/`, `kernels/`, `contexts/`, `runtimes/` with
    //! `ComposedNotebookRuntime`, the `FnRuntime` bundle and the testkit).
    pub use dyn_rt_notebook_runtime::*;
}

#[cfg(feature = "jupyter-notebook-runtime")]
pub mod jupyter_notebook_runtime {
    //! The jupyter-notebook-runtime module (ADR 0017): the Jupyter Messaging
    //! Protocol (v5.4) wire types (`JupyterMessage`/`JupyterHeader`/
    //! `JupyterChannel`) and the transport-agnostic server ports
    //! (`KernelBackend` with the protocol state machine as a provided
    //! `handle_request`, `KernelProvisioner`, `KernelManager` +
    //! `ChannelConnection`, `ContentsService`, `SessionManager`), plus the
    //! `fn` backend adapter (feature `jupyter-notebook-runtime-fn`) bridging a
    //! notebook-runtime `KernelDispatcher` into a `KernelBackend`.
    pub use dyn_rt_jupyter_notebook_runtime::*;
}

#[cfg(feature = "path-notebook")]
pub mod path_notebook {
    //! The path-notebook module (ADR 0013): the standard for path-keyed
    //! locator references — a `PathRegistry<EntityMap>` of references
    //! (`{scheme, …props, locators?, kernels?}`) executed through a
    //! `NotebookRuntime`, with the `PathNotebookRegistry` port (default
    //! `references_at`/`reference_at`/`run_at` use cases + an explicit
    //! default slot) and the `cell_ref`/`polyglot`/`composed` adapters.
    pub use dyn_rt_path_notebook::*;
}
