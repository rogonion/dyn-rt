//! Suite for `src/application/walk.rs`: the tree walks over collection kinds
//! (`validate_tree` / `convert_tree`) that invoke the registry step at each
//! concrete path. Driven end-to-end through a `ComposedSchemaRuntime` whose
//! registries run fn handlers (the in-process wiring).

#[path = "../common/mod.rs"]
mod common;

use common::fn_registry_with;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::fn_kernel::FnKernel;
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::runtimes::handler;
use dyn_rt_jupyter_notebook_runtime::domain::KernelDispatcherError;
use dyn_rt_path::RegexPathTokenizer;
use dyn_rt_path::application::parse_path;
use dyn_rt_path_notebook::adapters::composed::ComposedPathNotebookRuntime;
use dyn_rt_reflect::{EntityMap, Reflect, box_reflect, entity_map};
use dyn_rt_schema::adapters::composed::ComposedSchemaRuntime;
use dyn_rt_schema::application::{convert_tree, validate_tree};
use dyn_rt_schema::domain::{ConvertOptions, ValidateOptions};
use dyn_rt_test_support::{TestReport, new_test_title};

fn path(source: &str) -> dyn_rt_path::domain::RecursiveDescentSegments {
    parse_path(&RegexPathTokenizer, source)
}

/// parse_int: {value: string} -> {value: i64}
fn parse_int_kernel() -> FnKernel {
    FnKernel::new().register(
        "parse_int",
        &["value"],
        handler(|_ctx, args| {
            let text = args.get_str("value").ok_or_else(|| {
                KernelDispatcherError::ExecutionFailed("value is not a string".to_string())
            })?;
            let parsed: i64 = text.parse().map_err(|_| {
                KernelDispatcherError::ExecutionFailed(format!("cannot parse '{text}' as i64"))
            })?;
            Ok(entity_map! { "value" => box_reflect(parsed) })
        }),
    )
}

/// non_negative: {value: i64} -> {valid: bool, error?}
fn non_negative_kernel() -> FnKernel {
    FnKernel::new().register(
        "non_negative",
        &["value"],
        handler(|_ctx, args| {
            let value = args
                .get("value")
                .and_then(|v| v.reflect_scalar_i64())
                .ok_or_else(|| {
                    KernelDispatcherError::ExecutionFailed("value is not an i64".to_string())
                })?;
            if value >= 0 {
                Ok(entity_map! { "valid" => box_reflect(true) })
            } else {
                Ok(entity_map! {
                    "valid" => box_reflect(false),
                    "error" => box_reflect(format!("negative value {value}")),
                })
            }
        }),
    )
}

/// A schema runtime whose converter registry maps `$.price` -> parse_int.
fn price_runtime() -> ComposedSchemaRuntime {
    let converters = fn_registry_with(
        parse_int_kernel(),
        &[("price", "$.price", "parse_int")],
        None,
    );
    let validators = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters))
}

/// A schema runtime whose validator registry maps `$..b` -> non_negative.
fn lineage_validator_runtime() -> ComposedSchemaRuntime {
    let validators = fn_registry_with(
        non_negative_kernel(),
        &[("b_non_negative", "$..b", "non_negative")],
        None,
    );
    let converters = ComposedPathNotebookRuntime::with_fn_kernel(FnKernel::new());
    ComposedSchemaRuntime::new(Box::new(validators), Box::new(converters))
}

struct WalkCase {
    test_title: Option<String>,
    run: fn() -> Result<String, String>,
}

macro_rules! walk_case {
    ($run:expr $(, test_title = $title:expr)?) => {
        WalkCase {
            test_title: None $(.or(Some($title.to_string())))?,
            run: $run,
        }
    };
}

#[test]
fn walk_cases() {
    let test_data: Vec<_> = vec![
        walk_case!(
            || {
                let runtime = price_runtime();
                let data = entity_map! { "price" => box_reflect("5".to_string()) };
                let root = path("$");
                let options = ConvertOptions::new();
                let converted = block_on(convert_tree(&runtime, &data, &root, &options))
                    .map_err(|err| err.to_string())?;
                let map = converted
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .ok_or("converted root is not a map")?;
                let price = map.get("price").and_then(|v| v.reflect_scalar_i64());
                if price != Some(5) {
                    return Err(format!("expected price i64:5, got {price:?}"));
                }
                Ok("convert_tree converts $.price via the registry".to_string())
            },
            test_title = "convert_tree dispatches the registry step at the concrete child path"
        ),
        walk_case!(
            || {
                let runtime = price_runtime();
                let data = entity_map! { "name" => box_reflect("chair".to_string()) };
                let root = path("$");
                let options = ConvertOptions::new();
                let converted = block_on(convert_tree(&runtime, &data, &root, &options))
                    .map_err(|err| err.to_string())?;
                let map = converted
                    .reflect_as_any()
                    .downcast_ref::<EntityMap>()
                    .ok_or("converted root is not a map")?;
                if map.get_str("name") != Some("chair") {
                    return Err("unmatched path should pass through unchanged".to_string());
                }
                Ok("convert_tree passes nodes without a matching entry through".to_string())
            },
            test_title = "convert_tree leaves paths without entries untouched"
        ),
        walk_case!(
            || {
                let runtime = lineage_validator_runtime();
                let data = entity_map! { "a" => entity_map! { "b" => box_reflect(-1_i64) } };
                let root = path("$");
                let options = ValidateOptions::new();
                let outcome = block_on(validate_tree(&runtime, &data, &root, &options))
                    .map_err(|err| err.to_string())?;
                if outcome.valid() || outcome.errors.len() != 1 {
                    return Err(format!(
                        "expected 1 aggregated error, got {}",
                        outcome.errors.len()
                    ));
                }
                let message = outcome.errors[0].get_str("error");
                if message != Some("negative value -1") {
                    return Err(format!(
                        "error entry should carry the validator message, got {message:?}"
                    ));
                }
                Ok("validate_tree aggregates the descent-matched validator at $.a.b".to_string())
            },
            test_title = "validate_tree catches the invalid nested value via a $..b descent entry"
        ),
        walk_case!(
            || {
                let runtime = lineage_validator_runtime();
                let data = entity_map! { "a" => entity_map! { "b" => box_reflect(3_i64) } };
                let root = path("$");
                let options = ValidateOptions::new();
                let outcome = block_on(validate_tree(&runtime, &data, &root, &options))
                    .map_err(|err| err.to_string())?;
                if !outcome.valid() {
                    return Err("expected a valid outcome".to_string());
                }
                Ok("validate_tree passes a valid tree".to_string())
            },
            test_title = "validate_tree reports valid when the entry passes"
        ),
    ];

    let mut report = TestReport::new(
        "walk_cases",
        "Suite for src/application/walk.rs: validate_tree / convert_tree over the registry.",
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
