//! Cases for `src/domain/kernel.rs`: the per-entry execution runners —
//! `run_validator_entry` / `run_converter_entry` — driven by the mock executor
//! from `common` (no server: the kernel seam is executor-agnostic).

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_path::RegexPathTokenizer;
use dyn_rt_path::application::parse_path;
use dyn_rt_path_notebook::adapters::ComposedPathNotebookRuntime;
use dyn_rt_reflect::{box_reflect, entity_map};
use dyn_rt_schema::domain::kernel::{is_invalid, run_converter_entry, run_validator_entry};
use dyn_rt_test_support::{TestReport, new_test_title};

use super::common::{MockExecutor, fn_ref};

fn registry(executor: Rc<MockExecutor>) -> ComposedPathNotebookRuntime {
    ComposedPathNotebookRuntime::new(executor)
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn kernel_entry_runner_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some("is_invalid: only an explicit valid:false counts".to_string()),
            check: || {
                if is_invalid(&entity_map! { "value" => 1i64 }) {
                    return Some("no valid prop should be valid".to_string());
                }
                if !is_invalid(&entity_map! { "valid" => box_reflect(false) }) {
                    return Some("valid:false should be invalid".to_string());
                }
                if is_invalid(&entity_map! { "valid" => box_reflect(true) }) {
                    return Some("valid:true should be valid".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "run_validator_entry: valid result → None; valid:false → Some(result); executor error → Some({error, path})"
                    .to_string(),
            ),
            check: || {
                let path = parse_path(&RegexPathTokenizer, "$.a");
                let reference = fn_ref("check");
                let ok = registry(Rc::new(MockExecutor::new(entity_map! { "valid" => box_reflect(true) })));
                if block_on(run_validator_entry(&ok, &path, &box_reflect(1i64), &reference)).is_some() {
                    return Some("valid result should give None".to_string());
                }
                let bad = registry(Rc::new(MockExecutor::new(entity_map! {
                    "valid" => box_reflect(false),
                    "error" => box_reflect("nope".to_string()),
                })));
                let err = block_on(run_validator_entry(&bad, &path, &box_reflect(1i64), &reference));
                if err.as_ref()?.get_str("error") != Some("nope") {
                    return Some("invalid result should be returned".to_string());
                }
                let failing = registry(Rc::new(MockExecutor::failing("boom")));
                let err = block_on(run_validator_entry(&failing, &path, &box_reflect(1i64), &reference));
                let err = err?;
                if !err.get_str("error")?.contains("boom") || err.get_str("path") != Some("$.a") {
                    return Some("executor error should produce {error, path}".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some(
                "run_converter_entry: Ok(result) → result_value extraction; Err → attempt error string"
                    .to_string(),
            ),
            check: || {
                let path = parse_path(&RegexPathTokenizer, "$.a");
                let reference = fn_ref("conv");
                let ok = registry(Rc::new(MockExecutor::new(entity_map! { "value" => 42i64 })));
                let out = block_on(run_converter_entry(&ok, &path, &box_reflect("42".to_string()), &reference))
                    .ok()?;
                if out.reflect_scalar_i64() != Some(42) {
                    return Some(format!("converted = {:?}", out.reflect_scalar_i64()));
                }
                let failing = registry(Rc::new(MockExecutor::failing("nope")));
                match block_on(run_converter_entry(&failing, &path, &box_reflect(1i64), &reference)) {
                    Err(msg) if msg.contains("nope") => None,
                    Ok(v) => Some(format!("got Ok({})", v.reflect_stable_string())),
                    Err(msg) => Some(format!("got Err({msg})")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "kernel_entry_runner_cases",
        "per-entry execution runners (src/domain/kernel.rs) via a mock executor",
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
