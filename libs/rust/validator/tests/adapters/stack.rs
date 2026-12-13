//! Data-driven suite for src/adapters/stack.rs (ADR 0004/0009): DefaultValidator
//! driving a dyn-rt stack end-to-end — doc/set, per-path key-router lookup cells
//! (jsonpath rule first, type-key fallback), verdicts collected into the report.

use std::sync::Arc;

use dyn_rt_fn_kernel::adapters::directives::InvokePayload;
use dyn_rt_fn_kernel::domain::kernel::{FnRegistry, INVOKE_URI, register_fn};
use dyn_rt_key_router_kernel::domain::kernel::{
    JSONPATH_PROCESSOR, LookupKey, ResolvedDirective, TYPE_PROCESSOR,
};
use dyn_rt_key_router_kernel::domain::processor::LookupRegistry;
use dyn_rt_reflect::entity_map;
use dyn_rt_stack::{Stack, StackBuilder, compose_default_stack};
use dyn_rt_test_support::{TestReport, new_test_title};
use dyn_rt_validator::adapters::stack::DefaultValidator;
use dyn_rt_validator::application::register_default_validators;
use dyn_rt_validator::domain::{Validator, WalkConfig};

use crate::common::{prices_doc, register_is_positive};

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

/// Builds a ResolvedDirective from a typed invoke payload (toml body).
fn resolved_invoke(payload: &InvokePayload) -> ResolvedDirective {
    let directive = payload.to_directive("toml").expect("directive");
    ResolvedDirective::new(
        "toml",
        INVOKE_URI,
        &directive.body.clone().unwrap_or_default(),
    )
}

/// A stack with `is_positive` registered and a jsonpath rule `$..price` -> invoke
/// is_positive.
fn stack_with_price_rule() -> Stack {
    let stack = compose_default_stack();
    register_is_positive(stack.fn_registry().as_ref().unwrap());
    stack
        .key_registry()
        .unwrap()
        .register_new(
            JSONPATH_PROCESSOR,
            "price-rule",
            LookupKey::new("$..price".to_string()),
            resolved_invoke(&InvokePayload::new("is_positive")),
        )
        .expect("register price-rule");
    stack
}

/// Summarizes a report as `valid|checked|path:message,...`.
fn report_string(report: &dyn_rt_validator::domain::ValidationReport) -> String {
    let violations: Vec<String> = report
        .violations
        .iter()
        .map(|v| format!("{}:{}", v.path, v.message))
        .collect();
    format!(
        "{}|{}|{}",
        report.valid,
        report.checked,
        violations.join(",")
    )
}

#[test]
fn stack_validator_cases() {
    let test_data: Vec<Case> = vec![
        case!(
            || {
                let stack = stack_with_price_rule();
                let validator = DefaultValidator::new(stack);
                let report = validator
                    .validate(&prices_doc(&[5, 7]), &WalkConfig::default())
                    .unwrap();
                report_string(&report)
            },
            "true|2|",
            test_title = "e2e: all prices positive -> valid, 2 paths checked"
        ),
        case!(
            || {
                let stack = stack_with_price_rule();
                let validator = DefaultValidator::new(stack);
                let report = validator
                    .validate(&prices_doc(&[5, -1]), &WalkConfig::default())
                    .unwrap();
                report_string(&report)
            },
            "false|2|$.items[1].price:validator returned false",
            test_title = "e2e: one negative price -> violation at exactly $.items[1].price"
        ),
        case!(
            || {
                // type-key fallback: no jsonpath rules; rule on type "i64"
                let stack = compose_default_stack();
                register_is_positive(stack.fn_registry().as_ref().unwrap());
                stack
                    .key_registry()
                    .unwrap()
                    .register_new(
                        TYPE_PROCESSOR,
                        "i64-rule",
                        LookupKey::new("i64".to_string()),
                        resolved_invoke(&InvokePayload::new("is_positive")),
                    )
                    .unwrap();
                let validator = DefaultValidator::new(stack);
                let doc = entity_map! { "a" => 3i64, "b" => "x".to_string() };
                let report = validator.validate(&doc, &WalkConfig::default()).unwrap();
                report_string(&report)
            },
            "true|1|",
            test_title = "e2e: type fallback — only $.a (i64) has a rule; $.b (string) skipped"
        ),
        case!(
            || {
                // default validator fns: type "string" -> validator.type expect=string
                let stack = compose_default_stack();
                let registry = stack.fn_registry().as_ref().unwrap().clone();
                register_default_validators(registry.as_ref());
                stack
                    .key_registry()
                    .unwrap()
                    .register_new(
                        TYPE_PROCESSOR,
                        "string-rule",
                        LookupKey::new("string".to_string()),
                        resolved_invoke(
                            &InvokePayload::new("validator.type")
                                .arg_value("expect", &"string")
                                .unwrap(),
                        ),
                    )
                    .unwrap();
                let validator = DefaultValidator::new(stack);
                let doc = entity_map! { "name" => "x".to_string(), "age" => 3i64 };
                let report = validator.validate(&doc, &WalkConfig::default()).unwrap();
                report_string(&report)
            },
            "true|1|",
            test_title =
                "e2e: default validator.type via type rule — $.name (string) passes, $.age skipped"
        ),
        case!(
            || {
                // default validator fn FAILING: path rule $.age -> validator.type expect=string, age is i64
                let stack = compose_default_stack();
                let registry: Arc<dyn FnRegistry> = stack.fn_registry().unwrap();
                register_default_validators(registry.as_ref());
                stack
                    .key_registry()
                    .unwrap()
                    .register_new(
                        JSONPATH_PROCESSOR,
                        "age-rule",
                        LookupKey::new("$.age".to_string()),
                        resolved_invoke(
                            &InvokePayload::new("validator.type")
                                .arg_value("expect", &"string")
                                .unwrap(),
                        ),
                    )
                    .unwrap();
                let validator = DefaultValidator::new(stack);
                let doc = entity_map! { "age" => 3i64 };
                let report = validator.validate(&doc, &WalkConfig::default()).unwrap();
                report_string(&report)
            },
            "false|1|$.age:validator returned false",
            test_title = "e2e: validator.type mismatch (i64 vs string) -> violation"
        ),
        case!(
            || {
                // override seam: custom stack via StackBuilder with its own fn registry
                let fn_registry: Arc<dyn FnRegistry> =
                    Arc::new(dyn_rt_fn_kernel::adapters::registry::DefaultFnRegistry::new());
                register_is_positive(fn_registry.as_ref());
                let stack = StackBuilder::new().with_fn_registry(fn_registry).build();
                stack
                    .key_registry()
                    .unwrap()
                    .register_new(
                        JSONPATH_PROCESSOR,
                        "price-rule",
                        LookupKey::new("$..price".to_string()),
                        resolved_invoke(&InvokePayload::new("is_positive")),
                    )
                    .unwrap();
                let validator = DefaultValidator::new(stack);
                let report = validator
                    .validate(&prices_doc(&[2]), &WalkConfig::default())
                    .unwrap();
                report_string(&report)
            },
            "true|1|",
            test_title = "e2e: override seam — StackBuilder::with_fn_registry, custom registry drives the walk"
        ),
        case!(
            || {
                // Source::Fn: the doc comes from a registered fn's NATIVE return
                // value (doc.set value = invocation), not a wire literal
                let stack = stack_with_price_rule();
                let registry: Arc<dyn FnRegistry> = stack.fn_registry().unwrap();
                register_fn(registry.as_ref(), "source_doc", |_args, _ctx| {
                    Ok(dyn_rt_reflect::box_reflect(crate::common::prices_doc(&[
                        5, -1,
                    ])))
                });
                let config = WalkConfig {
                    source: dyn_rt_validator::domain::Source::Fn("source_doc".to_string()),
                    ..WalkConfig::default()
                };
                let validator = DefaultValidator::new(stack);
                // walked doc is all-valid; the sourced doc (from source_doc) has
                // the -1, so the violation proves the ctx doc came from the fn
                let doc = crate::common::prices_doc(&[5, 7]);
                let report = validator.validate(&doc, &config).unwrap();
                report_string(&report)
            },
            "false|2|$.items[1].price:validator returned false",
            test_title = "e2e: Source::Fn — doc.set via invocation of source_doc (native value, different from the walked doc); the violation proves the fn-sourced doc was validated"
        ),
        case!(
            || {
                // Source::CtxKey: the doc is a value the program stored in the
                // shared ctx (Stack::fn_context), pulled in via validator.ctx_source
                let stack = stack_with_price_rule();
                let registry: Arc<dyn FnRegistry> = stack.fn_registry().unwrap();
                register_default_validators(registry.as_ref());
                stack.fn_context().unwrap().set(
                    "doc",
                    dyn_rt_reflect::box_reflect(crate::common::prices_doc(&[5, -1])),
                );
                let config = WalkConfig {
                    source: dyn_rt_validator::domain::Source::CtxKey("doc".to_string()),
                    ..WalkConfig::default()
                };
                let validator = DefaultValidator::new(stack);
                // walked doc is all-valid; the ctx-sourced doc has the -1
                let doc = crate::common::prices_doc(&[5, 7]);
                let report = validator.validate(&doc, &config).unwrap();
                report_string(&report)
            },
            "false|2|$.items[1].price:validator returned false",
            test_title = "e2e: Source::CtxKey — doc set in-program via stack.fn_context() (different from the walked doc); the violation proves the ctx-sourced doc was validated"
        ),
    ];
    let mut report = TestReport::new(
        "stack_validator_cases",
        "validator adapters/stack: DefaultValidator end-to-end over a dyn-rt stack (src/adapters/stack.rs)",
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
