//! Data-driven suite for src/application/kernel/invoke.rs (ADR 0004/0009):
//! invoke-snippet parsing and recursive argument resolution (value /
//! invocation).

use dyn_rt_comrak_markdown::adapters::comrak::ComrakParser;
use dyn_rt_md_directive_old::application::with_parsed_directives;
use dyn_rt_reflect::{Reflect, entity_map};
use dyn_rt_rust_fn_kernel_old::application::kernel::{
    find_invoke, parse_invoke, parse_invoke_code, resolve_arguments, resolve_invoke,
};
use dyn_rt_test_support::{TestReport, new_test_title};

use crate::common::sample_registry;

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
fn parse_invoke_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let spec = parse_invoke(
                    "toml",
                    "fn_name = \"add\"\n\n[arguments.a]\ntype = \"value\"\nvalue = 2\n",
                )
                .unwrap();
                format!(
                    "{}|{}",
                    spec.fn_name,
                    spec.arguments.reflect_stable_string()
                )
            },
            "add|{a:{type:value,value:2}}",
            test_title = "toml invoke payload parses: fn_name + arguments table"
        ),
        case!(
            || {
                let spec = parse_invoke("json", r#"{"fn_name": "greet", "arguments": {"name": {"type": "value", "value": "ada"}}}"#).unwrap();
                format!(
                    "{}|{}",
                    spec.fn_name,
                    spec.arguments.reflect_stable_string()
                )
            },
            "greet|{name:{type:value,value:ada}}",
            test_title = "json invoke payload parses (secondary format)"
        ),
        case!(
            || parse_invoke("toml", "arguments = {}")
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "invoke parse error: invoke payload lacks a string fn_name",
            test_title = "missing fn_name is an InvokeParse error"
        ),
        case!(
            || parse_invoke("toml", "= bad")
                .err()
                .map(|e| e.to_string().lines().next().unwrap_or("").to_string())
                .unwrap_or_else(|| "no error".to_string()),
            "invoke parse error: deserialization failed: toml: TOML parse error at line 1, column 1",
            test_title = "invalid toml payload is an InvokeParse error"
        ),
        case!(
            || {
                let parser = ComrakParser::new();
                parse_invoke_code(&parser, "# no invoke snippet here\n")
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "invoke parse error: no dynrt.rust-fn-kernel.invoke snippet in cell",
            test_title = "cell without an invoke snippet is an InvokeParse error"
        ),
        case!(
            || {
                let parser = ComrakParser::new();
                let code = "```toml dynrt.rust-fn-kernel.invoke\nfn_name = \"add\"\n```\n";
                let directives =
                    with_parsed_directives(&parser, code, |_root, ds| ds.to_vec()).unwrap();
                let found = find_invoke(&directives)
                    .map(|d| format!("{}:{}", d.format, d.key.to_tag_string()))
                    .unwrap_or_default();
                let spec = parse_invoke_code(&parser, code).unwrap();
                format!("{}|{}", found, spec.fn_name)
            },
            "toml:rust-fn-kernel.invoke|add",
            test_title = "find_invoke locates the tagged snippet in the cell AST"
        ),
    ];
    let mut report = TestReport::new(
        "parse_invoke_cases",
        "rust-fn-kernel application invoke: parse_invoke / parse_invoke_code / find_invoke (src/application/kernel/invoke.rs)",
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

#[test]
fn resolve_arguments_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let registry = sample_registry();
                let args = parse_invoke("toml", "fn_name = \"add\"\n[arguments.a]\ntype = \"value\"\nvalue = 2\n[arguments.b]\ntype = \"value\"\nvalue = 3\n").unwrap();
                let (fn_name, resolved) = resolve_invoke(&args, &registry).unwrap();
                let out = registry.call(&fn_name, &resolved).unwrap();
                format!("{}|{}", fn_name, out.reflect_stable_string())
            },
            "add|5",
            test_title = "value args resolve from the snippet and the fn runs: add(2,3)=5"
        ),
        case!(
            || {
                let registry = sample_registry();
                let payload = "fn_name = \"shout\"\n[arguments.text]\ntype = \"invocation\"\nfn_name = \"greet\"\n[arguments.text.arguments.name]\ntype = \"value\"\nvalue = \"ada\"\n";
                let spec = parse_invoke("toml", payload).unwrap();
                let (fn_name, resolved) = resolve_invoke(&spec, &registry).unwrap();
                let out = registry.call(&fn_name, &resolved).unwrap();
                format!("{}|{}", fn_name, out.reflect_stable_string())
            },
            "shout|HELLO ADA!",
            test_title =
                "invocation arg: nested fn call produces the native value (shout(greet(ada)))"
        ),
        case!(
            || {
                let registry = sample_registry();
                let spec = parse_invoke(
                    "toml",
                    "fn_name = \"add\"\n[arguments.x]\ntype = \"mystery\"\n",
                )
                .unwrap();
                resolve_invoke(&spec, &registry)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "argument error: argument 'x' has unknown type 'mystery' (expected value|invocation)",
            test_title = "unknown arg type is an ArgError"
        ),
        case!(
            || {
                let registry = sample_registry();
                let spec = parse_invoke(
                    "toml",
                    "fn_name = \"add\"\n[arguments.a]\ntype = \"invocation\"\nfn_name = \"nope\"\n",
                )
                .unwrap();
                resolve_invoke(&spec, &registry)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "unknown fn: nope",
            test_title = "invocation of an unregistered fn is UnknownFn"
        ),
        case!(
            || {
                let registry = sample_registry();
                let spec = parse_invoke(
                    "toml",
                    "fn_name = \"add\"\n[arguments.a]\ntype = \"value\"\n",
                )
                .unwrap();
                resolve_invoke(&spec, &registry)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| "no error".to_string())
            },
            "argument error: value argument 'a' lacks a value",
            test_title = "value arg without a value is an ArgError"
        ),
        case!(
            || {
                let registry = sample_registry();
                let empty = dyn_rt_reflect::box_reflect(entity_map! {});
                let resolved = resolve_arguments(&*empty, &registry).unwrap();
                format!("{}", resolved.iter().count())
            },
            "0",
            test_title = "no arguments table resolves to an empty args map"
        ),
    ];
    let mut report = TestReport::new(
        "resolve_arguments_cases",
        "rust-fn-kernel application invoke: resolve_arguments / resolve_invoke (src/application/kernel/invoke.rs)",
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
