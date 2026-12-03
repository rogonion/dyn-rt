//! Cases for `src/domain/runtime.rs`: the `SchemaRuntime` PORT's default use
//! cases (`has_*_at`, vacuous-valid `validate_at`, `NoConverter` `convert_at`)
//! via `ComposedSchemaRuntime`.

use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::FnKernel;
use dyn_rt_path::{RegexPathTokenizer, parse_path};
use dyn_rt_reflect::box_reflect;
use dyn_rt_schema::adapters::runtime::composed::ComposedSchemaRuntime;
use dyn_rt_schema::domain::SchemaError;
use dyn_rt_schema::domain::runtime::SchemaRuntime;
use dyn_rt_schema::domain::{ConvertOptions, ValidateOptions};
use dyn_rt_test_support::{TestReport, new_test_title};

use super::common::fn_registry_with;

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn schema_runtime_port_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "has_converter_at / has_validator_at reflect the registries (incl. default only with the flag)"
                    .to_string(),
            ),
            check: || {
                let v = fn_registry_with(FnKernel::new(), &[("v", "$.a", "v")], Some("vd"));
                let c = fn_registry_with(FnKernel::new(), &[], None);
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let p = parse_path(&RegexPathTokenizer, "$.a");
                if !rt.has_validator_at(&p, false) || rt.has_converter_at(&p, false) {
                    return Some("has_*_at mismatch".to_string());
                }
                let other = parse_path(&RegexPathTokenizer, "$.other");
                if rt.has_validator_at(&other, false) || !rt.has_validator_at(&other, true) {
                    return Some("default should count only with include_default".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "validate_at with no entries is vacuously valid; convert_at with no entries is NoConverter"
                    .to_string(),
            ),
            check: || {
                let rt = ComposedSchemaRuntime::new(
                    Box::new(fn_registry_with(FnKernel::new(), &[], None)),
                    Box::new(fn_registry_with(FnKernel::new(), &[], None)),
                );
                let p = parse_path(&RegexPathTokenizer, "$.x");
                let outcome = block_on(rt.validate_at(&p, &box_reflect(1i64), &ValidateOptions::new()))
                    .ok()?;
                if !outcome.valid() {
                    return Some("no entries should be vacuously valid".to_string());
                }
                match block_on(rt.convert_at(&p, &box_reflect(1i64), &ConvertOptions::new())) {
                    Err(SchemaError::NoConverter { .. }) => None,
                    Ok(v) => Some(format!("expected NoConverter, got Ok({})", v.reflect_stable_string())),
                    Err(e) => Some(format!("expected NoConverter, got Err({e})")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "schema_runtime_port_cases",
        "SchemaRuntime port default use cases (src/domain/runtime.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.check)() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}

// ---------------------------------------------------------------------------
// Streaming (ADR 0011 amd 10): validate_at_events / convert_at_events stream
// each entry execution's outputs into the sink; the outcome/result is
// identical to the non-streaming variants.
// ---------------------------------------------------------------------------

#[test]
fn schema_runtime_streaming_cases() {
    use dyn_rt_notebook_runtime::adapters::kernels::fn_kernel::FnKernel;
    use dyn_rt_notebook_runtime::adapters::runtimes::handler;
    use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
    use dyn_rt_notebook_runtime::domain::ports::channel::OutputEvent;
    use dyn_rt_reflect::entity_map;

    type Case = (Option<String>, fn() -> Option<String>);
    let test_data: Vec<Case> = vec![
        (
            Some(
                "validate_at_events streams the validator's outputs into the sink and still aggregates the outcome"
                    .to_string(),
            ),
            || {
                let kernel = FnKernel::new().register(
                    "check",
                    &["value"],
                    handler(|_ctx, args| {
                        Ok(entity_map! {
                            "outputs" => vec![entity_map! { "output_type" => "stream".to_string(), "name" => "stdout".to_string(), "text" => format!("checking {}\n", args.get_i64("value").unwrap_or(0)) }],
                            "valid" => args.get_i64("value").unwrap_or(0) > 0,
                        })
                    }),
                );
                let v = fn_registry_with(kernel, &[("v", "$.a", "check")], None);
                let c = fn_registry_with(FnKernel::new(), &[], None);
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let p = parse_path(&RegexPathTokenizer, "$.a");
                let (sink, log) = CollectSink::new();
                let outcome = block_on(rt.validate_at_events(
                    &p,
                    &box_reflect(-1i64),
                    &ValidateOptions::new(),
                    &sink,
                ))
                .ok()?;
                if outcome.valid() {
                    return Some("value=-1 should be invalid".to_string());
                }
                if outcome.errors.len() != 1 {
                    return Some(format!("errors = {}", outcome.errors.len()));
                }
                let events = log.borrow();
                if events.len() != 2 {
                    return Some(format!("events = {}", events.len()));
                }
                match &events[0] {
                    OutputEvent::Stream { text, .. } if text == "checking -1\n" => {}
                    other => return Some(format!("event0 = {other:?}")),
                }
                match &events[1] {
                    OutputEvent::Result { data } if data.get("valid").is_some() => None,
                    other => Some(format!("event1 = {other:?}")),
                }
            },
        ),
        (
            Some("convert_at_events streams the converter's outputs and returns the same converted value".to_string()),
            || {
                let kernel = FnKernel::new().register(
                    "to_cents",
                    &["value"],
                    handler(|_ctx, args| {
                        Ok(entity_map! {
                            "outputs" => vec![entity_map! { "output_type" => "stream".to_string(), "name" => "stdout".to_string(), "text" => "converting\n".to_string() }],
                            "value" => args.get_i64("value").unwrap_or(0) * 100,
                        })
                    }),
                );
                let v = fn_registry_with(FnKernel::new(), &[], None);
                let c = fn_registry_with(kernel, &[("c", "$.price", "to_cents")], None);
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let p = parse_path(&RegexPathTokenizer, "$.price");
                let (sink, log) = CollectSink::new();
                let out = block_on(rt.convert_at_events(&p, &box_reflect(5i64), &ConvertOptions::new(), &sink)).ok()?;
                if out.reflect_scalar_i64() != Some(500) {
                    return Some(format!("out = {:?}", out.reflect_scalar_i64()));
                }
                let events = log.borrow();
                if events.len() != 2 {
                    return Some(format!("events = {}", events.len()));
                }
                match &events[0] {
                    OutputEvent::Stream { text, .. } if text == "converting\n" => None,
                    other => Some(format!("event0 = {other:?}")),
                }
            },
        ),
    ];
    let mut report = TestReport::new(
        "schema_runtime_streaming_cases",
        "validate_at_events / convert_at_events streaming variants (src/domain/runtime.rs)",
    );
    for (title, check) in &test_data {
        let title = new_test_title!(title.clone());
        report.begin_case(title.clone());
        match check() {
            None => report.pass(title.clone()),
            Some(reason) => report.fail_case(reason),
        }
    }
    report.finish();
}
