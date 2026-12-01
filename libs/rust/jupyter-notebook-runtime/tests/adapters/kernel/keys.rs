//! Adapter suite for `src/adapters/keys.rs` (ADR 0004/0009): the
//! standardized adapter-side key spellings (consts are the contract; domain
//! keeps only its own wire-contract keys in `domain::nbformat`).

use dyn_rt_jupyter_notebook_runtime::adapters::kernel::hooks::{
    HOOK_BEGIN, HOOK_END, HOOK_OUTPUT, HOOKS_KEY,
};
use dyn_rt_jupyter_notebook_runtime::adapters::kernel::keys::{
    CTX_CELL, CTX_DISPATCHER_CELL, CTX_DISPATCHER_CELLS, CTX_DISPATCHER_DESCRIPTOR,
    CTX_DISPATCHER_KERNELS, CTX_DISPATCHER_LAST_CELL, CTX_RUN, DESC_CONTRACTS, DESC_ID, DESC_KIND,
    DESC_LANGUAGES, DESC_SCHEMES, REF_DISPATCHER, REF_LOCATOR,
};
use dyn_rt_test_support::{TestReport, new_test_title};

#[test]
fn key_registry_cases() {
    let cases: Vec<(&str, &str)> = vec![
        ("dynrt:cell", CTX_CELL),
        ("dynrt:run", CTX_RUN),
        ("dynrt:hooks", HOOKS_KEY),
        ("dynrt:dispatcher.descriptor", CTX_DISPATCHER_DESCRIPTOR),
        ("dynrt:dispatcher.kernels", CTX_DISPATCHER_KERNELS),
        ("dynrt:dispatcher.last_cell", CTX_DISPATCHER_LAST_CELL),
        ("dynrt:dispatcher.cells", CTX_DISPATCHER_CELLS),
        ("dynrt:dispatcher.cell", CTX_DISPATCHER_CELL),
        ("begin", HOOK_BEGIN),
        ("output", HOOK_OUTPUT),
        ("end", HOOK_END),
        ("locator", REF_LOCATOR),
        ("dispatcher", REF_DISPATCHER),
        ("id", DESC_ID),
        ("kind", DESC_KIND),
        ("schemes", DESC_SCHEMES),
        ("contracts", DESC_CONTRACTS),
        ("languages", DESC_LANGUAGES),
    ];
    let mut report = TestReport::new(
        "key_registry_cases",
        "Adapter suite for src/adapters/keys.rs: standardized context/hook key spellings",
    );
    for (i, (want, got)) in cases.iter().enumerate() {
        report.begin_case(new_test_title!(Some(format!("key {i}: {want}"))));
        if want != got {
            report.fail_case(format!("expected {want:?}, got {got:?}"));
        }
    }
    report.finish();
}
