//! Adapter suite for `src/adapters/kind.rs` (ADR 0004/0009): the
//! execution-kind vocabulary read from the cell's metadata.dynrt.contract —
//! adapter-side, not domain.

use dyn_rt_jupyter_notebook_runtime::adapters::kernel::kind::ExecutionKind;
use dyn_rt_jupyter_notebook_runtime::domain::wire::{DYNRT_CONTRACT, DYNRT_METADATA};
use dyn_rt_jupyter_notebook_runtime::{EntityMap, box_reflect, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

/// A cell with the given `metadata.dynrt` map.
fn cell_with_dynrt(dynrt: EntityMap) -> EntityMap {
    let mut metadata = EntityMap::new();
    metadata.insert(DYNRT_METADATA, box_reflect(dynrt));
    entity_map! {
        "cell_type" => "code".to_string(),
        "metadata" => metadata,
    }
}

#[test]
fn execution_kind_cases() {
    let mut report = TestReport::new(
        "execution_kind_cases",
        "Adapter suite for src/adapters/kind.rs: ExecutionKind::of reads metadata.dynrt.contract",
    );

    report.begin_case(new_test_title!(Some(
        "metadata.dynrt.contract = \"fn\" is Callable".to_string()
    )));
    let cell = cell_with_dynrt(entity_map! { DYNRT_CONTRACT => "fn".to_string() });
    if ExecutionKind::of(&cell) != ExecutionKind::Callable {
        report.fail_case(format!(
            "expected Callable, got {:?}",
            ExecutionKind::of(&cell)
        ));
    }

    report.begin_case(new_test_title!(Some(
        "contract = \"script\" (or absent) is Script".to_string()
    )));
    let script = cell_with_dynrt(entity_map! { DYNRT_CONTRACT => "script".to_string() });
    let bare = entity_map! { "cell_type" => "code".to_string() };
    if ExecutionKind::of(&script) != ExecutionKind::Script
        || ExecutionKind::of(&bare) != ExecutionKind::Script
    {
        report.fail_case("expected Script for script/absent contract".to_string());
    }

    report.begin_case(new_test_title!(Some(
        "variant names are the adapter vocabulary for unsupported_signature".to_string()
    )));
    if ExecutionKind::Script.as_str() != "script" || ExecutionKind::Callable.as_str() != "callable"
    {
        report.fail_case("ExecutionKind::as_str must be script/callable".to_string());
    }
    report.finish();
}
