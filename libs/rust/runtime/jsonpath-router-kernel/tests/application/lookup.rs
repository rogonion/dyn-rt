//! Data-driven suite for src/application/kernel/lookup.rs (ADR 0004/0009):
//! find/is/parse of the lookup directive, resolve against the registry, and
//! AST injection of the resolved directive as a new un-stamped fence.

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_comrak_markdown::application::{parse, render};
use dyn_rt_comrak_markdown::domain::{Arena, AstNode};
use dyn_rt_jsonpath_router_kernel::application::kernel::{
    find_lookup_directive, inject_directive, is_lookup, parse_lookup_key, resolve_lookup,
};
use dyn_rt_jsonpath_router_kernel::domain::kernel::ResolvedDirective;
use dyn_rt_md_directive::application::extract;
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::{cell, lookup_cell, registry_with_ref};

struct Case {
    test_title: Option<String>,
    run: fn() -> String,
    expected: &'static str,
}

macro_rules! case {
    ($run:expr, $expected:expr $(, test_title = $title:expr)?) => {
        Case {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
            expected: $expected,
        }
    };
}

#[test]
fn lookup_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let set = extract(&lookup_cell("$.refs.add")).unwrap();
                let found = find_lookup_directive(&set).unwrap();
                format!("{}|{}", found.uri.to_uri_string(), is_lookup(found))
            },
            "dynrt://jsonpath-router-kernel/lookup|true",
            test_title = "find_lookup_directive finds the jsonpath-router-kernel directive; is_lookup true for /lookup"
        ),
        case!(
            || {
                // a cell with only a rust-fn directive: no lookup directive here
                let set = extract(&cell(
                    "dynrt://rust-fn-kernel/invoke",
                    "fn_name = \"add\"\n",
                ))
                .unwrap();
                let found = find_lookup_directive(&set);
                let other = set.as_slice().first().unwrap();
                format!("{}|{}", found.is_none(), is_lookup(other))
            },
            "true|false",
            test_title = "no jsonpath-router directive -> find returns None; other authority is not the lookup op"
        ),
        case!(
            || {
                let set = extract(&cell(
                    "dynrt://jsonpath-router-kernel/other",
                    "key = \"$.refs.add\"\n",
                ))
                .unwrap();
                let found = find_lookup_directive(&set).unwrap();
                format!("{}", is_lookup(found))
            },
            "false",
            test_title =
                "authority matches but path is not /lookup -> is_lookup false (unknown op)"
        ),
        case!(
            || {
                let set = extract(&lookup_cell("$.refs.add")).unwrap();
                let found = find_lookup_directive(&set).unwrap();
                parse_lookup_key(found).unwrap()
            },
            "$.refs.add",
            test_title = "parse_lookup_key reads the toml body's string key"
        ),
        case!(
            || {
                let set = extract(&cell(
                    "dynrt://jsonpath-router-kernel/lookup",
                    "key = [1, 2]\n",
                ))
                .unwrap();
                let found = find_lookup_directive(&set).unwrap();
                match parse_lookup_key(found) {
                    Err(err) => format!("err|{err}"),
                    Ok(_) => "ok".to_string(),
                }
            },
            "err|lookup parse error: lookup payload lacks a string key",
            test_title = "non-string key -> LookupParse error"
        ),
        case!(
            || {
                let set = extract(&lookup_cell("$.refs.add")).unwrap();
                let found = find_lookup_directive(&set).unwrap();
                let resolved = resolve_lookup(found, &registry_with_ref()).unwrap();
                resolved.uri.clone()
            },
            "dynrt://rust-fn-kernel/invoke",
            test_title = "resolve_lookup: '$.refs.add' -> the registered rust-fn invoke directive"
        ),
        case!(
            || {
                let set = extract(&lookup_cell("$.refs.nope")).unwrap();
                let found = find_lookup_directive(&set).unwrap();
                match resolve_lookup(found, &registry_with_ref()) {
                    Err(err) => format!("err|{err}"),
                    Ok(_) => "ok".to_string(),
                }
            },
            "err|no reference matches key '$.refs.nope'",
            test_title = "resolve_lookup with unknown key -> UnknownReference"
        ),
        case!(
            || {
                // inject: parse the lookup cell, inject the resolved directive,
                // re-render, re-extract -> two directives, second is the resolved one
                let code = lookup_cell("$.refs.add");
                let set = extract(&code).unwrap();
                let lookup = find_lookup_directive(&set).unwrap().clone();
                let resolved = resolve_lookup(&lookup, &registry_with_ref()).unwrap();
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
            },
            "2|toml:dynrt://jsonpath-router-kernel/lookup toml:dynrt://rust-fn-kernel/invoke",
            test_title =
                "inject_directive adds the resolved directive as a new fence; re-extract sees both"
        ),
        case!(
            || {
                // the injected fence's body survives the round trip
                let code = lookup_cell("$.refs.add");
                let set = extract(&code).unwrap();
                let lookup = find_lookup_directive(&set).unwrap().clone();
                let resolved = ResolvedDirective::new(
                    "toml",
                    "dynrt://rust-fn-kernel/invoke",
                    "fn_name = \"add\"\n",
                );
                let parser = ComrakParser::new();
                let arena: Arena<AstNode> = Arena::new();
                let root = parse(&parser, &arena, &code).unwrap();
                inject_directive(&arena, root, &lookup, &resolved).unwrap();
                let rendered = render(&parser, &arena, root).unwrap();
                let again = extract(&rendered).unwrap();
                let second = again.as_slice().get(1).unwrap();
                format!("{:?}", second.body)
            },
            "Some(\"fn_name = \\\"add\\\"\")",
            test_title = "injected directive keeps its exact body after render + re-extract"
        ),
    ];
    let mut report = TestReport::new(
        "jsonpath_router_lookup_cases",
        "jsonpath-router-kernel application: lookup parse/resolve/inject (src/application/kernel/lookup.rs)",
    );
    for case in &test_data {
        report.begin_case(new_test_title!(case.test_title));
        let got = (case.run)();
        if got != case.expected {
            report.fail_case(format!("expected {:?}, got {:?}", case.expected, got));
        }
    }
    report.finish();
}
