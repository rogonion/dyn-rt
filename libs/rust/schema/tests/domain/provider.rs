//! Cases for `src/domain/provider.rs`: the `SchemaProvider` PORT — registry
//! getters and the `set_*` swaps — via `ComposedSchemaProvider`.

use dyn_rt_notebook_runtime::adapters::runtimes::FnKernel;
use dyn_rt_path::{RegexPathTokenizer, parse_path};
use dyn_rt_schema::adapters::runtime::composed::ComposedSchemaProvider;
use dyn_rt_schema::domain::provider::SchemaProvider;
use dyn_rt_test_support::{TestReport, new_test_title};

use super::common::fn_registry_with;

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn schema_provider_port_cases() {
    let test_data: Vec<Case> = vec![Case {
        test_title: Some(
            "validators()/converters() return the registered registries; set_* swaps them"
                .to_string(),
        ),
        check: || {
            let v = fn_registry_with(FnKernel::new(), &[("v", "$.a", "v")], None);
            let c = fn_registry_with(FnKernel::new(), &[("c", "$.b", "c")], None);
            let mut provider = ComposedSchemaProvider::new(Box::new(v), Box::new(c));
            let p = parse_path(&RegexPathTokenizer, "$.a");
            if provider.validators().reference_at(&p).is_none() {
                return Some("validators() should resolve $.a".to_string());
            }
            if provider.converters().reference_at(&p).is_some() {
                return Some("converters() should not resolve $.a".to_string());
            }
            let v2 = fn_registry_with(FnKernel::new(), &[("v2", "$.z", "v2")], None);
            provider.set_validators(Box::new(v2));
            if provider.validators().reference_at(&p).is_some() {
                return Some("after set_validators the old entry should be gone".to_string());
            }
            if provider
                .validators()
                .reference_at(&parse_path(&RegexPathTokenizer, "$.z"))
                .is_none()
            {
                return Some("after set_validators the new entry should resolve".to_string());
            }
            None
        },
    }];
    let mut report = TestReport::new(
        "schema_provider_port_cases",
        "SchemaProvider port via ComposedSchemaProvider (src/domain/provider.rs)",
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
