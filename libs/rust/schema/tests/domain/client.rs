//! Cases for `src/domain/client.rs`: the `SchemaRuntime` PORT's default use
//! cases (`has_*_at`, `validate_at`, `convert_at`) driven through
//! `ComposedSchemaRuntime` with mock executors (no server).

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_path::application::parse_path;
use dyn_rt_path::{RegexPathTokenizer, SetMode};
use dyn_rt_path_notebook::adapters::ComposedPathNotebookRuntime;
use dyn_rt_reflect::{EntityMap, box_reflect, entity_map};
use dyn_rt_schema::adapters::server::composed::ComposedSchemaRuntime;
use dyn_rt_schema::domain::client::SchemaRuntime;
use dyn_rt_schema::domain::reference::{ConvertOptions, SchemaError, ValidateOptions};
use dyn_rt_test_support::{TestReport, new_test_title};

use super::common::{MockExecutor, fn_ref};

fn path(source: &str) -> dyn_rt_path::RecursiveDescentSegments {
    parse_path(&RegexPathTokenizer, source)
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn schema_runtime_port_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "has_converter_at / has_validator_at: empty registry → false; after register_ref → true; default only with include_default"
                    .to_string(),
            ),
            check: || {
                let mut v = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
                v.register_ref("price", "$.store.book[*].price", fn_ref("v"), SetMode::FailIfExists).ok()?;
                v.set_default(fn_ref("v_default"));
                let mut c = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
                c.register_ref("cents", "$.price", fn_ref("c"), SetMode::FailIfExists).ok()?;
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let p = path("$.store.book[0].price");
                if !rt.has_validator_at(&p, false) || rt.has_validator_at(&path("$.other"), false) {
                    return Some("has_validator_at mismatch".to_string());
                }
                if rt.has_validator_at(&path("$.other"), false) || !rt.has_validator_at(&path("$.other"), true) {
                    return Some("default should count only with include_default".to_string());
                }
                if !rt.has_converter_at(&path("$.price"), false) || rt.has_converter_at(&path("$.nope"), false) {
                    return Some("has_converter_at mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "validate_at: no entries → vacuously valid; best match invalid → one error; all_matches aggregates every match"
                    .to_string(),
            ),
            check: || {
                let mut v = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(entity_map! {
                    "valid" => box_reflect(false),
                    "error" => box_reflect("bad".to_string()),
                })));
                v.register_ref("wild", "$.a[*]", fn_ref("v"), SetMode::FailIfExists).ok()?;
                v.register_ref("exact", "$.a.b", fn_ref("v"), SetMode::FailIfExists).ok()?;
                let c = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let empty = ComposedSchemaRuntime::new(
                    Box::new(ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())))),
                    Box::new(ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())))),
                );
                let p = path("$.x.y");
                if !block_on(empty.validate_at(&p, &box_reflect(1i64), &ValidateOptions::new())).ok()?.valid() {
                    return Some("no entries should be vacuously valid".to_string());
                }
                let p = path("$.a.b");
                let out = block_on(rt.validate_at(&p, &box_reflect(1i64), &ValidateOptions::new())).ok()?;
                if out.errors.len() != 1 {
                    return Some(format!("best-match errors = {}", out.errors.len()));
                }
                let out = block_on(rt.validate_at(&p, &box_reflect(1i64), &ValidateOptions::new().all_matches(true))).ok()?;
                if out.errors.len() != 2 {
                    return Some(format!("all_matches errors = {}", out.errors.len()));
                }
                None
            },
        },
        Case {
            test_title: Some(
                "convert_at: no entries → NoConverter; best match Ok → value; try_all walks to lesser match on failure; all fail → ConversionFailed with attempts"
                    .to_string(),
            ),
            check: || {
                let mut c = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(entity_map! { "value" => 7i64 })));
                c.register_ref("exact", "$.a.b", fn_ref("c"), SetMode::FailIfExists).ok()?;
                c.register_ref("wild", "$.a[*]", fn_ref("c"), SetMode::FailIfExists).ok()?;
                let v = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
                let rt = ComposedSchemaRuntime::new(Box::new(v), Box::new(c));
                let empty = ComposedSchemaRuntime::new(
                    Box::new(ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())))),
                    Box::new(ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())))),
                );
                match block_on(empty.convert_at(&path("$.a.b"), &box_reflect(1i64), &ConvertOptions::new())) {
                    Err(SchemaError::NoConverter { .. }) => {}
                    Ok(v) => return Some(format!("expected NoConverter, got Ok({})", v.reflect_stable_string())),
                    Err(e) => return Some(format!("expected NoConverter, got Err({e})")),
                }
                let out = block_on(rt.convert_at(&path("$.a.b"), &box_reflect(1i64), &ConvertOptions::new())).ok()?;
                if out.reflect_scalar_i64() != Some(7) {
                    return Some("best match should win".to_string());
                }
                // failing executor: try_all falls through to the lesser match (same mock → still fails) → ConversionFailed with 2 attempts
                let mut c2 = ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::failing("nope")));
                c2.register_ref("exact", "$.a.b", fn_ref("c"), SetMode::FailIfExists).ok()?;
                c2.register_ref("wild", "$.a[*]", fn_ref("c"), SetMode::FailIfExists).ok()?;
                let rt2 = ComposedSchemaRuntime::new(
                    Box::new(ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())))),
                    Box::new(c2),
                );
                match block_on(rt2.convert_at(&path("$.a.b"), &box_reflect(1i64), &ConvertOptions::new().try_all(true))) {
                    Err(SchemaError::ConversionFailed { attempts, .. }) if attempts.len() == 2 => None,
                    Ok(v) => Some(format!("expected ConversionFailed(2 attempts), got Ok({})", v.reflect_stable_string())),
                    Err(e) => Some(format!("expected ConversionFailed(2 attempts), got Err({e})")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "schema_runtime_port_cases",
        "SchemaRuntime port default use cases via mock executors (src/domain/client.rs)",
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
