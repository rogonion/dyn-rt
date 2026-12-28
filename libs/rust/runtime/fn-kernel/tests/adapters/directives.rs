//! Data-driven suite for src/adapters/directives.rs (ADR 0004/0009): the
//! typed directive builders — InvokePayload/CtxPayload/CtxOp round-trips in
//! toml/json/yaml, FnCell compose -> parse -> typed_directives, from_cell, and
//! the to_invoke_spec bridge into the domain's resolve path.

use std::collections::BTreeMap;

use dyn_rt_fn_kernel::adapters::directives::{
    ArgumentPayload, CtxOp, CtxPayload, FnCell, InvokePayload, TypedDirective, ctx_uri, invoke_uri,
    typed_directives,
};
use dyn_rt_fn_kernel::domain::invoke::resolve_invoke;
use dyn_rt_md_directive::application::{Directives, extract};
use dyn_rt_test_support::{TestReport, new_test_title};
use std::future::Future;
use std::pin::Pin;

use crate::common::{err_kind, registry_with_basics};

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

/// The canonical nested invoke payload: add(a=2, b=double(x=21)).
fn nested_payload() -> InvokePayload {
    let mut inner = BTreeMap::new();
    inner.insert(
        "x".to_string(),
        ArgumentPayload::Value {
            value: serde_json::json!(21),
        },
    );
    InvokePayload::new("add")
        .arg_value("a", &2i64)
        .unwrap()
        .arg_invocation("b", "double", inner)
}

#[tokio::test]
async fn typed_builder_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            async {
                {
                    // toml round-trip: typed -> directive -> typed
                    let payload = nested_payload();
                    let directive = payload.to_directive("toml").unwrap();
                    assert_eq!(directive.uri.to_uri_string(), "dynrt://fn-kernel/invoke");
                    assert_eq!(directive.format, "toml");
                    let back = InvokePayload::from_directive(&directive).unwrap();
                    format!(
                        "{}|{}",
                        back == payload,
                        directive
                            .body
                            .as_deref()
                            .unwrap()
                            .contains("type = \"invocation\"")
                    )
                }
            },
            "true|true",
            test_title = "invoke payload toml round-trip (typed -> directive -> typed)"
        ),
        case!(
            async {
                {
                    // json + yaml round-trips: same typed payload, different wire format
                    let payload = nested_payload();
                    let mut same = true;
                    for format in ["json", "yaml"] {
                        let directive = payload.to_directive(format).unwrap();
                        assert_eq!(directive.format, format);
                        same &= InvokePayload::from_directive(&directive).unwrap() == payload;
                    }
                    format!("{same}")
                }
            },
            "true",
            test_title = "invoke payload json/yaml round-trips equal the toml one"
        ),
        case!(
            async {
                {
                    let payload = InvokePayload::new("add").arg_value("a", &2i64).unwrap();
                    let fence = payload.to_fence("toml").unwrap();
                    format!(
                        "{}|{}",
                        fence.starts_with("```toml dynrt://fn-kernel/invoke\n"),
                        fence.trim_end().ends_with("```")
                    )
                }
            },
            "true|true",
            test_title = "to_fence renders the spaced fence form"
        ),
        case!(
            async {
                {
                    // FnCell compose -> markdown -> parse -> typed views
                    let cell = FnCell::new()
                        .ctx(
                            CtxOp::Set,
                            Some(&CtxPayload::set("answer", &40i64).unwrap()),
                            "toml",
                        )
                        .unwrap()
                        .invoke(&InvokePayload::new("read_ctx"), "toml")
                        .unwrap()
                        .ctx(CtxOp::Keys, None, "toml")
                        .unwrap();
                    let markdown = cell.to_markdown();
                    let set = Directives::from_code(&markdown).unwrap();
                    let typed = typed_directives(&set).unwrap();
                    let summary: Vec<String> = typed
                        .iter()
                        .map(|(_, t)| match t {
                            TypedDirective::Invoke(p) => format!("invoke:{}", p.fn_name),
                            TypedDirective::Ctx(op, payload) => format!(
                                "ctx:{}:{}",
                                op.as_str(),
                                payload
                                    .as_ref()
                                    .and_then(|p| p.key.clone())
                                    .unwrap_or_default()
                            ),
                        })
                        .collect();
                    format!("{}|{}", cell.len(), summary.join(";"))
                }
            },
            "3|ctx:set:answer;invoke:read_ctx;ctx:keys:",
            test_title = "FnCell composes ctx/set + invoke + ctx/keys; parse + typed_directives reads them back"
        ),
        case!(
            async {
                {
                    // from_cell reads the first invoke directive out of raw markdown
                    let code = crate::common::invoke_cell_nested();
                    let payload = InvokePayload::from_cell(&code).unwrap().unwrap();
                    format!("{}|{}", payload.fn_name, payload == nested_payload())
                }
            },
            "add|true",
            test_title = "InvokePayload::from_cell extracts the typed payload from a cell"
        ),
        case!(
            async {
                {
                    // to_invoke_spec bridges into the domain resolve path
                    let payload = nested_payload();
                    let spec = payload.to_invoke_spec().unwrap();
                    let registry = registry_with_basics();
                    let ctx = dyn_rt_fn_kernel::domain::ctx::FnContext::new();
                    let (name, args) = resolve_invoke(&spec, &registry, &ctx).unwrap();
                    format!(
                        "{}|{}|{}",
                        name,
                        args.get("a").and_then(|v| v.reflect_scalar_i64()).unwrap(),
                        args.get("b").and_then(|v| v.reflect_scalar_i64()).unwrap()
                    )
                }
            },
            "add|2|42",
            test_title = "to_invoke_spec + domain resolve_invoke resolves value + invocation args"
        ),
        case!(
            async {
                {
                    // ctx deconstruct: typed op + payload from a directive
                    let directive = CtxOp::Set
                        .to_directive(Some(&CtxPayload::set("answer", &40i64).unwrap()), "toml")
                        .unwrap();
                    let (op, payload) = CtxOp::from_directive(&directive).unwrap();
                    format!(
                        "{}|{}|{}",
                        op == CtxOp::Set,
                        payload.as_ref().unwrap().key.as_deref().unwrap(),
                        payload.as_ref().unwrap().value.as_ref().unwrap()
                    )
                }
            },
            "true|answer|40",
            test_title = "CtxOp::to_directive/from_directive round-trip (set with key+value)"
        ),
        case!(
            async {
                {
                    // keys is a pure-URI directive: no body
                    let directive = CtxOp::Keys.to_directive(None, "toml").unwrap();
                    let (op, payload) = CtxOp::from_directive(&directive).unwrap();
                    format!(
                        "{}|{}|{}",
                        directive.uri.to_uri_string(),
                        op == CtxOp::Keys,
                        payload.is_none() && !directive.has_body()
                    )
                }
            },
            "dynrt://fn-kernel/ctx/keys|true|true",
            test_title = "ctx/keys is a pure-URI directive (no body)"
        ),
        case!(
            async {
                {
                    // error cases: foreign directive, unknown op path
                    let foreign = extract("```toml dynrt://other-kernel/x\ny = 1\n```\n").unwrap();
                    let foreign = foreign.as_slice()[0].clone();
                    let err1 = InvokePayload::from_directive(&foreign).unwrap_err();
                    let unknown = extract("```toml dynrt://fn-kernel/bogus\ny = 1\n```\n").unwrap();
                    let err2 = CtxOp::from_directive(&unknown.as_slice()[0]).unwrap_err();
                    format!("{}|{}", err_kind(&err1), err_kind(&err2))
                }
            },
            "Payload|Payload",
            test_title = "from_directive errors (Payload) on foreign uri / unknown op path"
        ),
        case!(
            async {
                {
                    // uri helpers
                    format!(
                        "{}|{}",
                        invoke_uri().to_uri_string(),
                        ctx_uri(CtxOp::Reset).to_uri_string()
                    )
                }
            },
            "dynrt://fn-kernel/invoke|dynrt://fn-kernel/ctx/reset",
            test_title = "invoke_uri / ctx_uri helpers"
        ),
    ];
    let mut report = TestReport::new(
        "fn_typed_directive_cases",
        "fn-kernel adapters: typed directive builders (src/adapters/directives.rs)",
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
