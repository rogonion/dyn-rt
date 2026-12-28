//! Data-driven suite for src/domain/lookup.rs (ADR 0004/0009):
//! find/is/parse of the lookup directive (any-value key + optional processor
//! type), resolve against the registry, and AST injection of the resolved
//! directive as a new un-stamped fence.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_key_router_kernel::domain::kernel::JSONPATH_PROCESSOR;
use dyn_rt_key_router_kernel::domain::lookup::{
    find_lookup_directive, inject_directive, is_lookup, parse_lookup, resolve_lookup,
};
use dyn_rt_md_directive::application::extract;
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{
    cell, lookup_cell, lookup_cell_typed, registry_with_hashmap_key, registry_with_jsonpath_ref,
};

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
async fn lookup_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    let set =
                        extract(&lookup_cell_typed(JSONPATH_PROCESSOR, "\"$.refs.add\"")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    format!("{}|{}", found.uri.to_uri_string(), is_lookup(found))
                }
            },
            "dynrt://key-router-kernel/lookup|true",
            test_title = "find_lookup_directive finds the key-router-kernel directive; is_lookup true for /lookup"
        ),
        case!(
            async {
                {
                    let set =
                        extract(&cell("dynrt://fn-kernel/invoke", "fn_name = \"add\"\n")).unwrap();
                    let found = find_lookup_directive(&set);
                    let other = set.as_slice().first().unwrap();
                    format!("{}|{}", found.is_none(), is_lookup(other))
                }
            },
            "true|false",
            test_title = "no key-router directive -> find returns None; other authority is not the lookup op"
        ),
        case!(
            async {
                {
                    let set =
                        extract(&cell("dynrt://key-router-kernel/other", "key = 1\n")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    format!("{}", is_lookup(found))
                }
            },
            "false",
            test_title =
                "authority matches but path is not /lookup -> is_lookup false (unknown op)"
        ),
        case!(
            async {
                {
                    // parse: default type is hashmap; key can be a number
                    let set = extract(&lookup_cell("42")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    let req = parse_lookup(found).unwrap();
                    format!("{}|{}", req.processor_type, req.key.stable_string())
                }
            },
            "hashmap|42",
            test_title =
                "parse_lookup: type defaults to hashmap; numeric key parses to LookupKey(42)"
        ),
        case!(
            async {
                {
                    let set =
                        extract(&lookup_cell_typed(JSONPATH_PROCESSOR, "\"$.refs.add\"")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    let req = parse_lookup(found).unwrap();
                    format!("{}|{}", req.processor_type, req.key.stable_string())
                }
            },
            "jsonpath|$.refs.add",
            test_title = "parse_lookup: explicit type=jsonpath with a string key"
        ),
        case!(
            async {
                {
                    let set =
                        extract(&cell("dynrt://key-router-kernel/lookup", "type = 42\n")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    match parse_lookup(found) {
                        Err(err) => format!("err|{err}"),
                        Ok(_) => "ok".to_string(),
                    }
                }
            },
            "err|lookup parse error: lookup payload lacks a key",
            test_title = "missing key -> LookupParse error"
        ),
        case!(
            async {
                {
                    // resolve via jsonpath processor
                    let set =
                        extract(&lookup_cell_typed(JSONPATH_PROCESSOR, "\"$.refs.add\"")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    let resolved =
                        resolve_lookup(found, registry_with_jsonpath_ref().as_ref()).unwrap();
                    resolved.uri.clone()
                }
            },
            "dynrt://fn-kernel/invoke",
            test_title = "resolve_lookup via jsonpath: '$.refs.add' -> the fn invoke directive"
        ),
        case!(
            async {
                {
                    // resolve via hashmap processor with a number key
                    let set = extract(&lookup_cell("42")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    let resolved =
                        resolve_lookup(found, registry_with_hashmap_key().as_ref()).unwrap();
                    resolved.uri.clone()
                }
            },
            "dynrt://fn-kernel/invoke",
            test_title = "resolve_lookup via default hashmap: key 42 -> the registered directive"
        ),
        case!(
            async {
                {
                    let set = extract(&lookup_cell("43")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    match resolve_lookup(found, registry_with_hashmap_key().as_ref()) {
                        Err(err) => format!("err|{err}"),
                        Ok(_) => "ok".to_string(),
                    }
                }
            },
            "err|no reference matches key '43'",
            test_title =
                "resolve_lookup with no match -> UnknownReference (key shown via stable string)"
        ),
        case!(
            async {
                {
                    let set = extract(&lookup_cell_typed("nope", "1")).unwrap();
                    let found = find_lookup_directive(&set).unwrap();
                    match resolve_lookup(found, registry_with_hashmap_key().as_ref()) {
                        Err(err) => format!("err|{err}"),
                        Ok(_) => "ok".to_string(),
                    }
                }
            },
            "err|unknown lookup processor type: 'nope'",
            test_title = "resolve_lookup with unregistered type -> UnknownProcessor"
        ),
        case!(
            async {
                {
                    // inject: parse the lookup cell, inject the resolved directive,
                    // re-render, re-extract -> two directives, second is the resolved one
                    let code = lookup_cell_typed(JSONPATH_PROCESSOR, "\"$.refs.add\"");
                    let set = extract(&code).unwrap();
                    let lookup = find_lookup_directive(&set).unwrap().clone();
                    let resolved =
                        resolve_lookup(&lookup, registry_with_jsonpath_ref().as_ref()).unwrap();
                    let parser = ComrakParser::new();
                    let arena: Arena<AstNode> = Arena::new();
                    let root = parse(&parser, &arena, &code).unwrap();
                    inject_directive(&arena, root, &lookup, &resolved).unwrap();
                    let rendered = render(&parser, &arena, root).unwrap();
                    let again = extract(&rendered).unwrap();
                    let uris: Vec<String> = again
                        .as_slice()
                        .iter()
                        .map(|d| format!("{}:{}", d.format, d.uri.to_uri_string()))
                        .collect();
                    format!("{}|{}", again.as_slice().len(), uris.join(" "))
                }
            },
            "2|toml:dynrt://key-router-kernel/lookup toml:dynrt://fn-kernel/invoke",
            test_title =
                "inject_directive adds the resolved directive as a new fence; re-extract sees both"
        ),
    ];
    let mut report = TestReport::new(
        "key_router_lookup_cases",
        "key-router-kernel application: lookup parse/resolve/inject (src/application/kernel/lookup.rs)",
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
