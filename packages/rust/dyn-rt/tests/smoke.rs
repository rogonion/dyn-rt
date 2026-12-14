//! Inline smoke test for the facade re-exports (ADR 0004 tier 3: this is not
//! data — it just proves the `dyn-rt` crate wiring exposes each feature
//! module's API; the data-driven suites live in each module crate, e.g.
//! `libs/rust/jsonpath/tests/`). One test per feature, gated on that feature.

#[cfg(feature = "reflect")]
#[test]
fn facade_reflect() {
    use dyn_rt::reflect::{Reflect, ReflectKind, kind_of};

    let value = 42i64;
    let reflected: &dyn Reflect = &value;
    assert_eq!(kind_of(reflected), ReflectKind::Scalar);
    assert_eq!(reflected.reflect_type_name(), "i64");
}

#[cfg(feature = "jsonpath")]
#[test]
fn facade_jsonpath() {
    let segments = dyn_rt::jsonpath::parse("$.store.book[0].title");
    assert_eq!(segments.to_string(), "$.store.book[0].title");
}

#[cfg(feature = "manipulation")]
#[test]
fn facade_manipulation() {
    assert!(dyn_rt::manipulation::are_equal(&1i64, &1i64));
    assert!(!dyn_rt::manipulation::are_equal(&1i64, &2i64));
}

#[cfg(feature = "metadatamodel")]
#[test]
fn facade_metadatamodel() {
    use dyn_rt::metadatamodel::core::Cardinality;

    assert!(matches!(Cardinality::default(), Cardinality::Array));
    assert_eq!(Cardinality::Single.as_str(), "single");
}

#[cfg(feature = "uri")]
#[test]
fn facade_uri() {
    let reference = dyn_rt::uri::parse("dynrt://md-uri-router-kernel/config?op=run#frag").unwrap();
    let rendered = dyn_rt::uri::render(&reference);
    assert!(rendered.starts_with("dynrt://md-uri-router-kernel/config"));
    assert!(rendered.contains("?op=run"));
    assert!(rendered.ends_with("#frag"));
}

#[cfg(feature = "uri-matcher")]
#[test]
fn facade_uri_matcher() {
    use dyn_rt::uri::UriReference;

    let pattern = dyn_rt::uri_matcher::parse_pattern("dynrt://kernel/config").unwrap();
    let reference = dyn_rt::uri::parse("dynrt://kernel/config").unwrap();
    match reference {
        UriReference::Absolute(uri) => assert!(dyn_rt::uri_matcher::matches(&pattern, &uri)),
        UriReference::Relative(_) => panic!("test uri must be absolute"),
    }
    let other = dyn_rt::uri::parse("dynrt://kernel/config").unwrap();
    match other {
        UriReference::Absolute(uri) => {
            assert!(!dyn_rt::uri_matcher::matches_str("dynrt://kernel/other", &uri).unwrap());
        }
        UriReference::Relative(_) => panic!("test uri must be absolute"),
    }
}

#[cfg(feature = "markdown")]
#[test]
fn facade_markdown() {
    fn assert_parser(_: &dyn dyn_rt::markdown::MarkdownParser) {}
    assert_parser(&dyn_rt::markdown::adapters::ComrakParser::new());
}

#[cfg(feature = "jupyter-protocol")]
#[test]
fn facade_jupyter_protocol() {
    let notebook = dyn_rt::jupyter_protocol::Notebook::from_map(dyn_rt::reflect::EntityMap::new());
    assert_eq!(notebook.cell_count(), 0);
}

#[cfg(feature = "jupyter-server")]
#[test]
fn facade_jupyter_server() {
    let contents = dyn_rt::jupyter_server::InMemoryContentsService::new();
    let _ = contents;
    let notebook: dyn_rt::jupyter_protocol::Notebook = dyn_rt::jupyter_server::empty_notebook();
    assert_eq!(notebook.cell_count(), 0);
}

#[cfg(feature = "jupyter-client")]
#[test]
fn facade_jupyter_client() {
    fn assert_transport<T: dyn_rt::jupyter_client::ClientTransport>() {}
    assert_transport::<dyn_rt::jupyter_client::InProcessTransport>();
}

#[cfg(feature = "md-directive")]
#[test]
fn facade_md_directive() {
    let code = "```toml dynrt://fn-kernel/invoke\nfn_name = \"ping\"\n```\n";
    let directives = dyn_rt::md_directive::Directives::from_code(code).unwrap();
    assert_eq!(directives.len(), 1);
}

#[cfg(feature = "md-uri-router-kernel")]
#[test]
fn facade_md_uri_router_kernel() {
    let registry = dyn_rt::md_uri_router_kernel::PatternUriKernelRegistry::new();
    let _ = registry;
}

#[cfg(feature = "fn-kernel")]
#[test]
fn facade_fn_kernel() {
    use dyn_rt::fn_kernel::FnRegistry;

    let registry = dyn_rt::fn_kernel::DefaultFnRegistry::new();
    assert!(registry.snapshot().is_empty());
}

#[cfg(feature = "key-router-kernel")]
#[test]
fn facade_key_router_kernel() {
    let registry = dyn_rt::key_router_kernel::DefaultLookupRegistry::new();
    let _ = registry;
}

#[cfg(feature = "manipulation-kernel")]
#[test]
fn facade_manipulation_kernel() {
    use dyn_rt::fn_kernel::{DefaultFnRegistry, FnRegistry};

    let registry = DefaultFnRegistry::new();
    dyn_rt::manipulation_kernel::register_manipulation(&registry);
    assert!(!registry.snapshot().is_empty());
}

#[cfg(feature = "stack")]
#[test]
fn facade_stack() {
    use std::sync::Arc;

    let stack = dyn_rt::stack::compose_default_stack();
    let _server: Arc<dyn dyn_rt::jupyter_server::Server> = stack.server();
    let _client: Arc<dyn dyn_rt::jupyter_client::Client> = stack.client();
    assert!(stack.fn_registry().is_some());
    assert!(stack.key_registry().is_some());
}
