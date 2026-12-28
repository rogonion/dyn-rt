//! dyn-rt — the dynamic runtime library (Rust facade).
//!
//! dyn-rt is a dynamic layer over a language's own data types (built-ins and
//! user-defined structs/classes): JSONPath-style paths over any reflected
//! tree, runtime reflection, get/set/delete manipulation, a metadata model on
//! top — plus a Jupyter-protocol runtime (server, client, and markdown-code
//! kernels) where every kernel exchange is a standard `.ipynb` notebook cell
//! (ADR 0018). There is no built-in JSON value model; dynamic maps are
//! `EntityMap` from `reflect`.
//!
//! One crate, one cargo feature per module, so dependents only compile what
//! they use (ADR 0003). Module crates live at `libs/rust/<module>/` (data
//! shape) and `libs/rust/runtime/<module>/` (Jupyter runtime); each facade
//! module re-exports its crate's public API unchanged.
//!
//! Data-shape modules (default features):
//!
//! - `reflect` — runtime reflection: `Reflect*` traits, `EntityMap`,
//!   `box_reflect`, kind routing, clone/apply, built-in adapters.
//! - `jsonpath` — JSONPath AST, parse pipeline, `PathRegistry`/`LineageIndex`
//!   ports with regex-tokenizer + trie adapters.
//! - `manipulation` — get / set / delete / for_each at a JSONPath over any
//!   reflected value (`DynObject`, string-path adapters).
//! - `metadatamodel` — the metadata model as an extensible `EntityMap` tree
//!   with subdomains (core, address, rows, groupindex, fieldcolumns, database,
//!   filter, iter, flattener, unflattener).
//! - `uri` — RFC 3986 URI parse/render tree (plus percent-codec helpers).
//! - `uri-matcher` — URI pattern matching (wildcards) over parsed URIs.
//! - `markdown` — markdown (micromark + GFM via comrak) parse/render AST.
//!
//! Jupyter runtime modules (opt-in features, `libs/rust/runtime/`, ADR 0018).
//! ASYNC-FIRST (ADR 0025): every port method that does work returns a future
//! (`#[async_trait(?Send)]`), so local and remote implementations share one
//! contract; the crate never depends on an executor — drive the futures with
//! your own runtime (tokio in tests/examples only).
//!
//! - `jupyter-protocol` — nbformat + wire-message domain/application.
//! - `jupyter-server` — `Server` port + `DefaultJupyterServer` adapter.
//! - `jupyter-client` — `Client` port + `DefaultJupyterClient` adapter.
//! - `md-directive` — markdown code-block + URI-tag directive extraction.
//! - `md-uri-router-kernel` — middleware kernel routing cells by URI pattern.
//! - `fn-kernel` — endpoint kernel executing a shared `FnRegistry`.
//! - `key-router-kernel` — endpoint kernel routing by lookup key (jsonpath, …).
//! - `manipulation-kernel` — registers get/set/delete fns into an `FnRegistry`.
//! - `stack` — `compose_default_stack()` wiring server + client + all kernels.

#[cfg(feature = "reflect")]
pub mod reflect {
    //! Runtime reflection over native Rust types: `Reflect*` traits,
    //! `EntityMap`, `box_reflect`, kind routing (`kind_of`, `children`),
    //! clone/apply/stable-string/are-equal, built-in adapters, and the
    //! `Reflect`/`ReflectStruct`/`ReflectEnum` derive macros.
    pub use dyn_rt_reflect::*;
}

#[cfg(feature = "reflect-derive")]
pub mod reflect_derive {
    //! Proc-macro derives backing `reflect` (also re-exported by
    //! [`crate::reflect`]); enabled directly for downstream crates that want
    //! the macros without the full reflect runtime surface.
    pub use dyn_rt_reflect_derive::*;
}

#[cfg(feature = "jsonpath")]
pub mod jsonpath {
    //! JSONPath over any reflected tree: AST (domain), parse/registry use
    //! cases (application), regex tokenizer + trie lineage index (adapters).
    pub use dyn_rt_jsonpath::*;

    /// Parse a JSONPath string into its AST using the default regex
    /// tokenizer. Example: `$.store.book[0].title`.
    pub fn parse(path: &str) -> RecursiveDescentSegments {
        parse_path(&RegexPathTokenizer, path)
    }
}

#[cfg(feature = "manipulation")]
pub mod manipulation {
    //! Dynamic manipulation of reflected data: get / set / delete / for_each /
    //! are_equal at a JSONPath, `DynObject` wrapper, string-path adapters.
    pub use dyn_rt_manipulation::*;
}

#[cfg(feature = "metadatamodel")]
pub mod metadatamodel {
    //! The metadata model as an extensible `EntityMap` tree; one submodule per
    //! subdomain: core, address, rows, groupindex, fieldcolumns, database,
    //! filter, iter, flattener, unflattener.
    pub use dyn_rt_metadatamodel::*;
}

#[cfg(feature = "uri")]
pub mod uri {
    //! RFC 3986 URI parsing/rendering to/from a domain tree, plus
    //! percent-decode helpers and a builder.
    pub use dyn_rt_uri::*;
}

#[cfg(feature = "uri-matcher")]
pub mod uri_matcher {
    //! URI pattern compilation and matching (scheme/authority/path wildcards)
    //! over parsed [`crate::uri`] trees; serde_json adapter for patterns.
    pub use dyn_rt_uri_matcher::*;
}

#[cfg(feature = "markdown")]
pub mod markdown {
    //! Markdown parsing/rendering (micromark + GFM via comrak): AST domain,
    //! parse/render use cases, `ComrakParser` adapter.
    pub use dyn_rt_comrak_markdown::*;
}

#[cfg(feature = "jupyter-protocol")]
pub mod jupyter_protocol {
    //! The Jupyter wire protocol: nbformat v4 domain (notebook/cell/outputs)
    //! and server message domain + application use cases.
    pub use dyn_rt_jupyter_protocol::*;
}

#[cfg(feature = "jupyter-server")]
pub mod jupyter_server {
    //! What it means to be a Jupyter server: the `Server` port (contents,
    //! kernels, sessions) plus the default in-process adapter
    //! `DefaultJupyterServer` with `InMemoryContentsService`.
    pub use dyn_rt_jupyter_server::*;
}

#[cfg(feature = "jupyter-client")]
pub mod jupyter_client {
    //! What it means to be a Jupyter client: the `Client` port plus the
    //! `DefaultJupyterClient` adapter with in-process transport.
    pub use dyn_rt_jupyter_client::*;
}

#[cfg(feature = "md-directive")]
pub mod md_directive {
    //! Markdown directives: code blocks (toml/json/yaml/…) tagged by a URI,
    //! extracted from cell code into a queryable `Directives` collector.
    pub use dyn_rt_md_directive::*;
}

#[cfg(feature = "md-uri-router-kernel")]
pub mod md_uri_router_kernel {
    //! The markdown URI router middleware kernel: extracts directives, matches
    //! the first one's URI+code-format against a `UriKernelRegistry`, stamps
    //! the cell, and forwards it downstream. `DefaultMdUriRouterKernel` adapter.
    pub use dyn_rt_md_uri_router_kernel::*;
}

#[cfg(feature = "fn-kernel")]
pub mod fn_kernel {
    //! The function kernel (endpoint): executes functions from a shareable
    //! `FnRegistry` (`DefaultFnRegistry`) driven by fn-kernel directives.
    pub use dyn_rt_fn_kernel::*;
}

#[cfg(feature = "key-router-kernel")]
pub mod key_router_kernel {
    //! The key router kernel (endpoint): routes by lookup key (string/jsonpath
    //! via registered lookup processors) through a `LookupRegistry`.
    pub use dyn_rt_key_router_kernel::*;
}

#[cfg(feature = "manipulation-kernel")]
pub mod manipulation_kernel {
    //! Registers the manipulation methods (get/set/delete/doc-get/…) as
    //! functions into an `FnRegistry`, so notebooks drive manipulation through
    //! the fn-kernel pathway.
    pub use dyn_rt_manipulation_kernel::*;
}

#[cfg(feature = "stack")]
pub mod stack {
    //! The composed runtime stack: `compose_default_stack()` / `StackBuilder`
    //! wiring a default server + client + md-uri-router-kernel + fn-kernel +
    //! key-router-kernel + manipulation-kernel, all ports overridable.
    pub use dyn_rt_stack::*;
}
