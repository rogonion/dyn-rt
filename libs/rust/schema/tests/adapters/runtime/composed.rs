//! Suite for `src/adapters/composed.rs`: `ComposedSchemaRuntime` — the
//! registry use cases (`convert_at` / `validate_at` / `has_*_at` / provider
//! override) over jsonpath-notebook registries executed by the fn kernel.

#[path = "../../common/mod.rs"]
mod common;

use common::fn_registry_with;
use dyn_rt_jsonpath::RegexPathTokenizer;
use dyn_rt_jsonpath::application::parse_path;
use dyn_rt_jsonpath_notebook::adapters::ComposedPathContentsService;
use dyn_rt_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_notebook_runtime::adapters::runtimes::handler;
use dyn_rt_notebook_runtime::domain::KernelError;
use dyn_rt_reflect::{Reflect, box_reflect, entity_map};
use dyn_rt_rust_fn::FnSource;
use dyn_rt_schema::SchemaError;
use dyn_rt_schema::adapters::runtime::composed::{ComposedSchemaProvider, ComposedSchemaRuntime};
use dyn_rt_schema::domain::{ConvertOptions, SchemaRuntime, ValidateOptions};
use dyn_rt_test_support::{TestReport, new_test_title};

fn path(source: &str) -> dyn_rt_jsonpath::domain::RecursiveDescentSegments {
    parse_path(&RegexPathTokenizer, source)
}

/// double: {value: i64} -> {value: 2*value}
fn double() -> Box<dyn dyn_rt_notebook_runtime::adapters::runtimes::Handler> {
    handler(|_ctx, args| {
        let value = args
            .get("value")
            .and_then(|v| v.reflect_scalar_i64())
            .ok_or_else(|| KernelError::Execute("value is not an i64".to_string()))?;
        Ok(entity_map! { "value" => box_reflect(value * 2) })
    })
}

/// triple: {value: i64} -> {value: 3*value}
fn triple() -> Box<dyn dyn_rt_notebook_runtime::adapters::runtimes::Handler> {
    handler(|_ctx, args| {
        let value = args
            .get("value")
            .and_then(|v| v.reflect_scalar_i64())
            .ok_or_else(|| KernelError::Execute("value is not an i64".to_string()))?;
        Ok(entity_map! { "value" => box_reflect(value * 3) })
    })
}

/// always_fails: converter that errors, to exercise try_all / ConversionFailed.
fn always_fails() -> Box<dyn dyn_rt_notebook_runtime::adapters::runtimes::Handler> {
    handler(|_ctx, _args| Err(KernelError::Execute("boom".to_string())))
}

/// non_negative validator: {valid: bool}
fn non_negative() -> Box<dyn dyn_rt_notebook_runtime::adapters::runtimes::Handler> {
    handler(|_ctx, args| {
        let value = args
            .get("value")
            .and_then(|v| v.reflect_scalar_i64())
            .ok_or_else(|| KernelError::Execute("value is not an i64".to_string()))?;
        Ok(entity_map! { "valid" => box_reflect(value >= 0) })
    })
}

/// Extract the error from a convert_at result, mapping Ok to a test failure.
fn expect_schema_err(
    result: Result<Box<dyn Reflect>, SchemaError>,
    context: &str,
) -> Result<SchemaError, String> {
    match result {
        Ok(value) => Err(format!(
            "{context}: expected an error, got Ok({})",
            value.reflect_type_name()
        )),
        Err(err) => Ok(err),
    }
}

struct ComposedCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
}

macro_rules! composed_case {
    ($run:expr $(, test_title = $title:expr)?) => {
        ComposedCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
        }
    };
}

#[test]
fn composed_runtime_cases() {
    let test_data: Vec<_> = vec![
        composed_case!(
            || {
                // best match wins: $.a.b (exact) over $.a.* (wildcard)
                let kernel = FnSource::new()
                    .register("double", &["value"], double())
                    .register("triple", &["value"], triple());
                let converters = fn_registry_with(
                    kernel,
                    &[("exact", "$.a.b", "double"), ("wild", "$.a.*", "triple")],
                    None,
                );
                let validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                let got = block_on(runtime.convert_at(
                    &path("$.a.b"),
                    &box_reflect(5_i64),
                    &ConvertOptions::new(),
                ))
                .map_err(|err| err.to_string())?;
                if got.reflect_scalar_i64() != Some(10) {
                    return Err(format!(
                        "best match should double to 10, got {:?}",
                        got.reflect_scalar_i64()
                    ));
                }
                Ok("best-scored entry (exact) runs first".to_string())
            },
            test_title = "convert_at runs the best-scored match first"
        ),
        composed_case!(
            || {
                // failing best match: try_all walks down to the wildcard entry
                let kernel = FnSource::new()
                    .register("fails", &["value"], always_fails())
                    .register("triple", &["value"], triple());
                let converters = fn_registry_with(
                    kernel,
                    &[("exact", "$.a.b", "fails"), ("wild", "$.a.*", "triple")],
                    None,
                );
                let validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                let options = ConvertOptions::new().try_all(true);
                let got =
                    block_on(runtime.convert_at(&path("$.a.b"), &box_reflect(5_i64), &options))
                        .map_err(|err| err.to_string())?;
                if got.reflect_scalar_i64() != Some(15) {
                    return Err(format!(
                        "try_all should fall through to triple=15, got {:?}",
                        got.reflect_scalar_i64()
                    ));
                }
                // without try_all: single attempt -> ConversionFailed with 1 attempt
                let err = expect_schema_err(
                    block_on(runtime.convert_at(
                        &path("$.a.b"),
                        &box_reflect(5_i64),
                        &ConvertOptions::new(),
                    )),
                    "single attempt should fail",
                )?;
                match err {
                    SchemaError::ConversionFailed { attempts, .. } if attempts.len() == 1 => {}
                    other => {
                        return Err(format!(
                            "expected ConversionFailed with 1 attempt, got {other:?}"
                        ));
                    }
                }
                Ok("try_all walks to lesser matches; without it the best attempt's failure is reported".to_string())
            },
            test_title =
                "convert_at try_all falls through; otherwise ConversionFailed aggregates attempts"
        ),
        composed_case!(
            || {
                // no pattern matches $.x: NoConverter without default
                let converters = fn_registry_with(
                    FnSource::new().register("double", &["value"], double()),
                    &[("a", "$.a", "double")],
                    None,
                );
                let validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                let err = expect_schema_err(
                    block_on(runtime.convert_at(
                        &path("$.x"),
                        &box_reflect(1_i64),
                        &ConvertOptions::new().include_default(true),
                    )),
                    "no match + no default slot set should be NoConverter",
                )?;
                if !matches!(err, SchemaError::NoConverter { .. }) {
                    return Err(format!("expected NoConverter, got {err:?}"));
                }
                Ok("no match and no default slot -> NoConverter".to_string())
            },
            test_title = "convert_at without any match (or default) is NoConverter"
        ),
        composed_case!(
            || {
                // include_default triggers the explicit default slot last
                let mut converters = fn_registry_with(
                    FnSource::new().register("triple", &["value"], triple()),
                    &[],
                    None,
                );
                converters.set_default(dyn_rt_notebook_runtime::adapters::runtimes::fn_ref(
                    "triple",
                    entity_map! {},
                ));
                let validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                let got = block_on(runtime.convert_at(
                    &path("$.anything"),
                    &box_reflect(5_i64),
                    &ConvertOptions::new().include_default(true),
                ))
                .map_err(|err| err.to_string())?;
                if got.reflect_scalar_i64() != Some(15) {
                    return Err(format!(
                        "default slot should triple to 15, got {:?}",
                        got.reflect_scalar_i64()
                    ));
                }
                // without include_default the default does NOT run
                let err = expect_schema_err(
                    block_on(runtime.convert_at(
                        &path("$.anything"),
                        &box_reflect(5_i64),
                        &ConvertOptions::new(),
                    )),
                    "default must not run without include_default",
                )?;
                if !matches!(err, SchemaError::NoConverter { .. }) {
                    return Err(format!(
                        "expected NoConverter without include_default, got {err:?}"
                    ));
                }
                Ok("explicit default slot runs only with include_default".to_string())
            },
            test_title = "the explicit default slot is opt-in via include_default"
        ),
        composed_case!(
            || {
                let validators = fn_registry_with(
                    FnSource::new().register("non_negative", &["value"], non_negative()),
                    &[("b", "$..b", "non_negative")],
                    None,
                );
                let converters = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                // valid case
                let outcome = block_on(runtime.validate_at(
                    &path("$.x.b"),
                    &box_reflect(2_i64),
                    &ValidateOptions::new(),
                ))
                .map_err(|err| err.to_string())?;
                if !outcome.valid() {
                    return Err("2 should validate".to_string());
                }
                // invalid case: valid:false lands in errors
                let outcome = block_on(runtime.validate_at(
                    &path("$.x.b"),
                    &box_reflect(-2_i64),
                    &ValidateOptions::new(),
                ))
                .map_err(|err| err.to_string())?;
                if outcome.valid() || outcome.errors.len() != 1 {
                    return Err(format!(
                        "-2 should produce exactly 1 error, got {}",
                        outcome.errors.len()
                    ));
                }
                // no entries at all: vacuously valid
                let outcome = block_on(runtime.validate_at(
                    &path("$.zzz"),
                    &box_reflect(1_i64),
                    &ValidateOptions::new(),
                ))
                .map_err(|err| err.to_string())?;
                if !outcome.valid() {
                    return Err("no entries should be vacuously valid".to_string());
                }
                // has_validator_at
                if !runtime.has_validator_at(&path("$.x.b"), false)
                    || runtime.has_validator_at(&path("$.zzz"), false)
                {
                    return Err("has_validator_at wrong".to_string());
                }
                Ok("validate_at valid/invalid/vacuous + has_validator_at".to_string())
            },
            test_title = "validate_at outcomes and has_validator_at"
        ),
        composed_case!(
            || {
                // set_provider swaps the whole provider
                let validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let converters = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                let mut runtime =
                    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters));
                if runtime.has_converter_at(&path("$.a"), false) {
                    return Err("fresh runtime should have no converters".to_string());
                }
                let new_converters = fn_registry_with(
                    FnSource::new().register("double", &["value"], double()),
                    &[("a", "$.a", "double")],
                    None,
                );
                let new_validators = ComposedPathContentsService::new(
                    FnSource::new(),
                    dyn_rt_rust_fn::FnKernel::new(),
                );
                runtime.set_provider(Box::new(ComposedSchemaProvider::new(
                    Box::new(new_validators),
                    Box::new(new_converters),
                )));
                if !runtime.has_converter_at(&path("$.a"), false) {
                    return Err("after set_provider the new registry should be visible".to_string());
                }
                let got = block_on(runtime.convert_at(
                    &path("$.a"),
                    &box_reflect(4_i64),
                    &ConvertOptions::new(),
                ))
                .map_err(|err| err.to_string())?;
                if got.reflect_scalar_i64() != Some(8) {
                    return Err(format!(
                        "expected 8 after provider swap, got {:?}",
                        got.reflect_scalar_i64()
                    ));
                }
                Ok("set_provider swaps the registries".to_string())
            },
            test_title = "set_provider override is visible to the runtime use cases"
        ),
        composed_case!(
            || {
                // with_fn wires ONE shared default NotebookRuntime for BOTH
                // registries (schema overrides the contents port, never the runtime)
                let runtime = ComposedSchemaRuntime::with_fn(FnSource::new().register(
                    "double",
                    &["value"],
                    double(),
                ));
                let via_validators = runtime.provider().validators().runtime() as *const _;
                let via_converters = runtime.provider().converters().runtime() as *const _;
                if !std::ptr::eq(via_validators, via_converters) {
                    return Err("validators and converters should share ONE runtime".to_string());
                }
                if !std::ptr::eq(via_validators, runtime.runtime() as *const _) {
                    return Err(
                        "ComposedSchemaRuntime::runtime() should be that same runtime".to_string(),
                    );
                }
                Ok(
                    "with_fn shares one default ComposedNotebookRuntime across both registries"
                        .to_string(),
                )
            },
            test_title = "with_fn shares ONE default NotebookRuntime between the two registries (ADR 0011 amd 20)"
        ),
    ];

    let mut report = TestReport::new(
        "composed_runtime_cases",
        "Suite for src/adapters/composed.rs: ComposedSchemaRuntime registry use cases.",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        match (case.run)() {
            Ok(_) => report.pass(title.clone()),
            Err(message) => report.fail_case(message),
        }
    }
    report.finish();
}
