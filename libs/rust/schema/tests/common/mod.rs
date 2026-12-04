#![allow(clippy::duplicate_mod)]
#[allow(unused_imports)]
pub use dyn_rt_test_support::fixtures;

use dyn_rt_jsonpath::domain::SetMode;
use dyn_rt_jsonpath_notebook::adapters::ComposedPathContentsService;
use dyn_rt_notebook_runtime::adapters::runtimes::fn_ref;
use dyn_rt_reflect::entity_map;
use dyn_rt_rust_fn::FnSource;

/// Build a registry backed by an fn kernel that runs the given slug for each (name, path) ref.
#[allow(dead_code)]
pub fn fn_registry_with(
    kernel: FnSource,
    refs: &[(&str, &str, &str)],
    default: Option<&str>,
) -> ComposedPathContentsService {
    let mut runtime = ComposedPathContentsService::new(kernel, dyn_rt_rust_fn::FnKernel::new());
    for (name, path, slug) in refs {
        runtime
            .register_ref(
                name,
                path,
                fn_ref(slug, entity_map! {}),
                SetMode::FailIfExists,
            )
            .expect("register_ref failed in test setup");
    }
    if let Some(slug) = default {
        runtime.set_default(fn_ref(slug, entity_map! {}));
    }
    runtime
}
