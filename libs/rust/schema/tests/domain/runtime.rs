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
