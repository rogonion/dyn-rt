//! Data-driven suite for src/adapters/directives.rs (ADR 0004/0009): the
//! typed lookup-directive builders — LookupPayload round-trips in
//! toml/json/yaml, from_cell, the to_lookup_request bridge into the domain
//! resolve path, ResolvedDirective fence builders, and error cases.

use dyn_rt_key_router_kernel::adapters::directives::{LookupPayload, lookup_of, lookup_uri};
use dyn_rt_key_router_kernel::domain::kernel::{
    HASHMAP_PROCESSOR, JSONPATH_PROCESSOR, ResolvedDirective,
};
use dyn_rt_key_router_kernel::domain::lookup::resolve_lookup;
use dyn_rt_md_directive::application::extract;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{lookup_cell_typed, registry_with_jsonpath_ref};

struct Case {
    test_title: Option<String>,
    run: Box<dyn Fn() -> Pin<Box<dyn Future<Output = String>>>>,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: Box::new(|| Box::pin($run)),
            expected: $expected,
        }
    };
}

#[tokio::test]
async fn typed_builder_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    // toml round-trip: typed -> directive -> typed (hashmap number key)
                    let payload = LookupPayload::hashmap(&42i64).unwrap();
                    let directive = payload.to_directive("toml").unwrap();
                    assert_eq!(
                        directive.uri.to_uri_string(),
                        "dynrt://key-router-kernel/lookup"
                    );
                    let back = LookupPayload::from_directive(&directive).unwrap();
                    format!(
                        "{}|{}",
                        back == payload,
                        directive.body.as_deref().unwrap().contains("key = 42")
                    )
                }
            },
            "true|true",
            test_title = "hashmap payload toml round-trip (typed -> directive -> typed)"
        ),
        case!(
            async {
                {
                    // jsonpath payload: json + yaml round-trips equal the toml one
                    let payload = LookupPayload::jsonpath("$.refs.add");
                    assert_eq!(payload.processor(), JSONPATH_PROCESSOR);
                    let mut same = true;
                    for format in ["toml", "json", "yaml"] {
                        let directive = payload.to_directive(format).unwrap();
                        same &= LookupPayload::from_directive(&directive).unwrap() == payload;
                    }
                    format!("{same}")
                }
            },
            "true",
            test_title = "jsonpath payload round-trips in toml/json/yaml"
        ),
        case!(
            async {
                {
                    let payload = LookupPayload::jsonpath("$.refs.add");
                    let fence = payload.to_fence("toml").unwrap();
                    format!(
                        "{}|{}",
                        fence.starts_with("```toml dynrt://key-router-kernel/lookup\n"),
                        fence.contains("type = \"jsonpath\"")
                            && fence.contains("key = \"$.refs.add\"")
                    )
                }
            },
            "true|true",
            test_title = "to_fence renders the spaced fence with type + key"
        ),
        case!(
            async {
                {
                    // from_cell + lookup_of read the typed payload out of a cell
                    let code = lookup_cell_typed("jsonpath", "\"$.refs.add\"");
                    let payload = LookupPayload::from_cell(&code).unwrap().unwrap();
                    let set = extract(&code).unwrap();
                    let via_set = lookup_of(&set).unwrap().unwrap();
                    format!(
                        "{}|{}|{}",
                        payload == via_set,
                        payload.processor_type.as_deref().unwrap(),
                        payload.key
                    )
                }
            },
            "true|jsonpath|\"$.refs.add\"",
            test_title = "from_cell / lookup_of extract the typed payload from a parsed cell"
        ),
        case!(
            async {
                {
                    // to_lookup_request bridges into the domain resolve path
                    let payload = LookupPayload::jsonpath("$.refs.add");
                    let request = payload.to_lookup_request().unwrap();
                    let registry = registry_with_jsonpath_ref();
                    let directive = payload.to_directive("toml").unwrap();
                    let resolved = resolve_lookup(&directive, registry.as_ref()).unwrap();
                    format!(
                        "{}|{}|{}",
                        request.processor_type,
                        request.key.stable_string(),
                        resolved.uri
                    )
                }
            },
            "jsonpath|$.refs.add|dynrt://fn-kernel/invoke",
            test_title =
                "to_lookup_request + domain resolve_lookup resolves to the registered directive"
        ),
        case!(
            async {
                {
                    // hashmap default: no type field serialized
                    let payload = LookupPayload::hashmap(&"greeting".to_string()).unwrap();
                    assert_eq!(payload.processor(), HASHMAP_PROCESSOR);
                    let directive = payload.to_directive("toml").unwrap();
                    let body = directive.body.as_deref().unwrap();
                    format!(
                        "{}|{}",
                        !body.contains("type"),
                        body.contains("key = \"greeting\"")
                    )
                }
            },
            "true|true",
            test_title = "hashmap payload omits the type field (default processor)"
        ),
        case!(
            async {
                {
                    // ResolvedDirective (inject side) builds a directive / fence
                    let resolved = ResolvedDirective::new(
                        "toml",
                        "dynrt://fn-kernel/invoke",
                        "fn_name = \"add\"\n",
                    );
                    let directive = resolved.to_directive().unwrap();
                    let fence = resolved.to_fence().unwrap();
                    format!(
                        "{}|{}",
                        directive.uri.to_uri_string(),
                        fence.contains("```toml dynrt://fn-kernel/invoke")
                    )
                }
            },
            "dynrt://fn-kernel/invoke|true",
            test_title = "ResolvedDirective::to_directive/to_fence build the injected fence"
        ),
        case!(
            async {
                {
                    // error: foreign directive -> Payload error
                    let foreign =
                        extract("```toml dynrt://fn-kernel/invoke\nfn_name = \"add\"\n```\n")
                            .unwrap();
                    let err = LookupPayload::from_directive(&foreign.as_slice()[0]).unwrap_err();
                    format!("{}", err.to_string().contains("not a lookup directive"))
                }
            },
            "true",
            test_title = "from_directive errors (Payload) on a non-lookup directive"
        ),
        case!(
            async { { lookup_uri().to_uri_string() } },
            "dynrt://key-router-kernel/lookup",
            test_title = "lookup_uri helper"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_typed_directive_cases",
        "key-router-kernel adapters: typed lookup directive builders (src/adapters/directives.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)().await;
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
