//! Cases for `src/domain/server.rs`: the `SchemaProvider` PORT — registry
//! getters and the `set_*` swaps — via `ComposedSchemaProvider`.

use std::rc::Rc;

use dyn_rt_path::{RegexPathTokenizer, SetMode, parse_path};
use dyn_rt_path_notebook::adapters::ComposedPathNotebookRuntime;
use dyn_rt_reflect::EntityMap;
use dyn_rt_schema::adapters::server::composed::ComposedSchemaProvider;
use dyn_rt_schema::domain::server::SchemaProvider;
use dyn_rt_test_support::{TestReport, new_test_title};

use super::common::{MockExecutor, fn_ref};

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
            let mut v =
                ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
            v.register_ref("v", "$.a", fn_ref("v"), SetMode::FailIfExists)
                .ok()?;
            let mut c =
                ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
            c.register_ref("c", "$.b", fn_ref("c"), SetMode::FailIfExists)
                .ok()?;
            let mut provider = ComposedSchemaProvider::new(Box::new(v), Box::new(c));
            let p = parse_path(&RegexPathTokenizer, "$.a");
            if provider.validators().reference_at(&p).is_none() {
                return Some("validators() should resolve $.a".to_string());
            }
            if provider.converters().reference_at(&p).is_some() {
                return Some("converters() should not resolve $.a".to_string());
            }
            let mut v2 =
                ComposedPathNotebookRuntime::new(Rc::new(MockExecutor::new(EntityMap::new())));
            v2.register_ref("v2", "$.z", fn_ref("v2"), SetMode::FailIfExists)
                .ok()?;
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
        "SchemaProvider port via ComposedSchemaProvider (src/domain/server.rs)",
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
