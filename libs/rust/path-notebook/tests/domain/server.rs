//! Cases for `src/domain/server.rs`: the `PathNotebookRegistry` PORT's default
//! use cases (`references_at`/`reference_at`/`run_at`), driven by the mock
//! executor from `super::client`.

use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_path::{
    ComposedPathRegistry, PathRegistry, RegexPathTokenizer, SetMode, parse_path, register_path,
};
use dyn_rt_path_notebook::domain::client::ReferenceExecutor;
use dyn_rt_path_notebook::domain::reference::{REF_FN, REFERENCE_SCHEME, SCHEME_FN};
use dyn_rt_path_notebook::domain::server::PathNotebookRegistry;
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

use super::client::MockExecutor;

struct StubRegistry {
    registry: ComposedPathRegistry<EntityMap>,
    executor: Rc<MockExecutor>,
    default: Option<EntityMap>,
}

impl StubRegistry {
    fn new(executor: Rc<MockExecutor>) -> Self {
        StubRegistry {
            registry: ComposedPathRegistry::new(),
            executor,
            default: None,
        }
    }

    fn add(&mut self, name: &str, path: &str, reference: EntityMap) {
        register_path(
            &RegexPathTokenizer,
            &mut self.registry,
            name,
            path,
            reference,
            SetMode::FailIfExists,
        )
        .unwrap();
    }
}

impl PathNotebookRegistry for StubRegistry {
    fn registry(&self) -> &dyn PathRegistry<EntityMap> {
        &self.registry
    }

    fn executor(&self) -> &dyn ReferenceExecutor {
        &*self.executor
    }

    fn default_reference(&self) -> Option<&EntityMap> {
        self.default.as_ref()
    }
}

fn fn_ref(slug: &str) -> EntityMap {
    entity_map! { REFERENCE_SCHEME => SCHEME_FN.to_string(), REF_FN => slug.to_string() }
}

struct RunCase {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn registry_port_cases() {
    let test_data: Vec<RunCase> = vec![
        RunCase {
            test_title: Some(
                "references_at returns ALL matches in score order (exact before wildcard before root)"
                    .to_string(),
            ),
            check: || {
                let executor = Rc::new(MockExecutor::new(EntityMap::new()));
                let mut reg = StubRegistry::new(executor);
                reg.add("root", "$", fn_ref("root"));
                reg.add("wild", "$.store.book[*]", fn_ref("wild"));
                reg.add("exact", "$.store.book[0].price", fn_ref("exact"));
                let path = parse_path(&RegexPathTokenizer, "$.store.book[0].price");
                let names: Vec<String> = reg
                    .references_at(&path)
                    .iter()
                    .map(|(entry, _)| entry.name.clone())
                    .collect();
                if names != ["exact", "wild", "root"] {
                    return Some(format!("order = {names:?}"));
                }
                None
            },
        },
        RunCase {
            test_title: Some("reference_at is the best match; run_at executes it via the executor with args".to_string()),
            check: || {
                let executor = Rc::new(MockExecutor::new(entity_map! { "value" => 7i64 }));
                let calls = executor.calls.clone();
                let mut reg = StubRegistry::new(executor);
                reg.add("price", "$.store.book[*].price", fn_ref("to_cents"));
                let path = parse_path(&RegexPathTokenizer, "$.store.book[2].price");
                let entry = reg.reference_at(&path)?;
                if entry.value.get_str(REF_FN) != Some("to_cents") {
                    return Some("wrong best match".to_string());
                }
                let out = block_on(reg.run_at(
                    &path,
                    Some(&entity_map! { "value" => 5i64 }),
                    false,
                ));
                match out {
                    Ok(result) if result.get_i64("value") == Some(7) => {
                        let calls = calls.borrow();
                        if calls.len() != 1 || calls[0].1.as_ref()?.get_i64("value") != Some(5) {
                            return Some(format!("executor calls = {:?}", calls.len()));
                        }
                        None
                    }
                    other => Some(format!("run_at = {other:?}")),
                }
            },
        },
        RunCase {
            test_title: Some("run_at with no pattern match: NotFound without flag, explicit default with include_default=true".to_string()),
            check: || {
                let executor = Rc::new(MockExecutor::new(EntityMap::new()));
                let mut reg = StubRegistry::new(executor);
                reg.add("price", "$.store.book[*].price", fn_ref("to_cents"));
                reg.default = Some(fn_ref("fallback"));
                let path = parse_path(&RegexPathTokenizer, "$.cart.total");
                let err = block_on(reg.run_at(&path, None, false))
                    .err()
                    .map(|e| e.to_string());
                if err.as_deref() != Some("reference not found: $.cart.total") {
                    return Some(format!("err = {err:?}"));
                }
                let ok = block_on(reg.run_at(&path, None, true));
                if ok.is_err() {
                    return Some("default not triggered".to_string());
                }
                None
            },
        },
        RunCase {
            test_title: Some("a root-level `$` pattern is just the least-specific match, never an implicit default".to_string()),
            check: || {
                let executor = Rc::new(MockExecutor::new(EntityMap::new()));
                let mut reg = StubRegistry::new(executor);
                reg.add("root", "$", fn_ref("root"));
                let path = parse_path(&RegexPathTokenizer, "$.a.b");
                // `$` matches, but it is a PATTERN match — not the default slot
                let entry = reg.reference_at(&path)?;
                if entry.value.get_str(REF_FN) != Some("root") {
                    return Some("root pattern did not match".to_string());
                }
                if reg.default_reference().is_some() {
                    return Some("default slot should be empty".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "registry_port_cases",
        "PathNotebookRegistry default use cases with a mock ReferenceExecutor (src/domain/server.rs)",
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
