//! Domain-layer suite for path-notebook (ADR 0004/0009): tests mirror
//! `src/domain/` — `reference.rs`: the reference vocabulary keys, the
//! `PathNotebookError` vocabulary, and the `PathNotebookRegistry` port's
//! default use cases (`references_at`/`reference_at`/`run_at`) driven by a
//! mock `ReferenceExecutor`.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on;
use dyn_rt_path::{
    ComposedPathRegistry, PathRegistry, RegexPathTokenizer, SetMode, parse_path, register_path,
};
use dyn_rt_path_notebook::domain::{
    PathNotebookError, PathNotebookRegistry, REF_ARGS, REF_CELL, REF_FN, REF_NOTEBOOK,
    REFERENCE_SCHEME, ReferenceExecutor, SCHEME_CELL, SCHEME_FN,
};
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

// -- vocabulary keys -----------------------------------------------------------

struct KeyCase {
    test_title: Option<String>,
    actual: &'static str,
    expected: &'static str,
}

#[test]
fn key_registry_cases() {
    let test_data = vec![
        KeyCase {
            test_title: Some("reference scheme key is \"scheme\"".to_string()),
            actual: REFERENCE_SCHEME,
            expected: "scheme",
        },
        KeyCase {
            test_title: Some("fn scheme is \"fn\" and fn slug prop is \"fn\"".to_string()),
            actual: SCHEME_FN,
            expected: "fn",
        },
        KeyCase {
            test_title: Some("fn slug prop".to_string()),
            actual: REF_FN,
            expected: "fn",
        },
        KeyCase {
            test_title: Some("args prop is \"args\"".to_string()),
            actual: REF_ARGS,
            expected: "args",
        },
        KeyCase {
            test_title: Some(
                "cell scheme is \"cell\" (not a reserved keyword in any language)".to_string(),
            ),
            actual: SCHEME_CELL,
            expected: "cell",
        },
        KeyCase {
            test_title: Some("cell/notebook props".to_string()),
            actual: REF_CELL,
            expected: "cell",
        },
        KeyCase {
            test_title: None,
            actual: REF_NOTEBOOK,
            expected: "notebook",
        },
    ];
    let mut report = TestReport::new(
        "key_registry_cases",
        "reference vocabulary keys (src/domain/reference.rs)",
    );
    for case in &test_data {
        let title = new_test_title!(case.test_title);
        report.begin_case(title.clone());
        if case.actual != case.expected {
            report.fail_case(format!(
                "expected {:?}, got {:?}",
                case.expected, case.actual
            ));
        } else {
            report.pass(title.clone());
        }
    }
    report.finish();
}

// -- error vocabulary ------------------------------------------------------------

#[test]
fn error_display_covers_all_variants() {
    let cases: Vec<(PathNotebookError, &str)> = vec![
        (
            PathNotebookError::NotFound("$.a".into()),
            "reference not found: $.a",
        ),
        (
            PathNotebookError::UnsupportedScheme("uri".into()),
            "unsupported reference scheme: \"uri\"",
        ),
        (
            PathNotebookError::ExecutionFailed("boom".into()),
            "execution failed: boom",
        ),
        (
            PathNotebookError::Timeout("msg-1".into()),
            "reply deadline exceeded: msg-1",
        ),
        (
            PathNotebookError::Adapter(Box::new(PathNotebookError::NotFound("x".into()))),
            "adapter error: reference not found: x",
        ),
    ];
    for (err, expected) in cases {
        assert_eq!(err.to_string(), expected);
    }
    let err = PathNotebookError::Adapter(Box::new(PathNotebookError::Timeout("t".into())));
    assert_eq!(
        std::error::Error::source(&err).map(|s| s.to_string()),
        Some("reply deadline exceeded: t".to_string())
    );
}

// -- port defaults with a mock executor ------------------------------------------

type CallLog = Rc<RefCell<Vec<(EntityMap, Option<EntityMap>)>>>;

/// A mock executor: records each (reference, args) and returns a fixed entity.
struct MockExecutor {
    calls: CallLog,
    result: EntityMap,
}

impl MockExecutor {
    fn new(result: EntityMap) -> Self {
        MockExecutor {
            calls: Rc::new(RefCell::new(Vec::new())) as CallLog,
            result,
        }
    }
}

#[async_trait(?Send)]
impl ReferenceExecutor for MockExecutor {
    async fn execute(
        &self,
        reference: &EntityMap,
        args: Option<&EntityMap>,
    ) -> Result<EntityMap, PathNotebookError> {
        self.calls
            .borrow_mut()
            .push((reference.clone(), args.cloned()));
        Ok(self.result.clone())
    }
}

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
        "PathNotebookRegistry default use cases with a mock ReferenceExecutor (src/domain/reference.rs)",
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
