//! Cases for `src/domain/client.rs`: the `ReferenceExecutor` PORT contract,
//! driven by a mock. The mock doubles as the test double for the `server`
//! suite (`super::server`), which drives the `PathNotebookRegistry` defaults
//! through it.

use std::cell::RefCell;
use std::rc::Rc;

use async_trait::async_trait;
use dyn_rt_path_notebook::domain::client::ReferenceExecutor;
use dyn_rt_path_notebook::domain::reference::PathNotebookError;
use dyn_rt_reflect::{EntityMap, entity_map};
use dyn_rt_test_support::{TestReport, new_test_title};

pub type CallLog = Rc<RefCell<Vec<(EntityMap, Option<EntityMap>)>>>;

/// A mock executor: records each (reference, args) and returns a fixed result
/// (or a fixed error).
pub struct MockExecutor {
    pub calls: CallLog,
    pub result: EntityMap,
    pub error: Option<String>,
}

impl MockExecutor {
    pub fn new(result: EntityMap) -> Self {
        MockExecutor {
            calls: Rc::new(RefCell::new(Vec::new())) as CallLog,
            result,
            error: None,
        }
    }

    pub fn failing(msg: &str) -> Self {
        MockExecutor {
            calls: Rc::new(RefCell::new(Vec::new())) as CallLog,
            result: EntityMap::new(),
            error: Some(msg.to_string()),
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
        match &self.error {
            Some(msg) => Err(PathNotebookError::ExecutionFailed(msg.clone())),
            None => Ok(self.result.clone()),
        }
    }
}

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn reference_executor_port_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some(
                "execute passes the reference and args through and returns the result entity"
                    .to_string(),
            ),
            check: || {
                let executor = MockExecutor::new(entity_map! { "value" => 42i64 });
                let calls = executor.calls.clone();
                let reference =
                    entity_map! { "scheme" => "fn".to_string(), "fn" => "to_cents".to_string() };
                let args = entity_map! { "value" => 5i64 };
                let out = dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on(
                    executor.execute(&reference, Some(&args)),
                )
                .ok()?;
                if out.get_i64("value") != Some(42) {
                    return Some(format!("out = {:?}", out.get_i64("value")));
                }
                let calls = calls.borrow();
                if calls.len() != 1 {
                    return Some(format!("calls = {}", calls.len()));
                }
                if calls[0].0.get_str("fn") != Some("to_cents")
                    || calls[0].1.as_ref()?.get_i64("value") != Some(5)
                {
                    return Some("recorded (reference, args) mismatch".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some("executor errors propagate unchanged".to_string()),
            check: || {
                let executor = MockExecutor::failing("kaboom");
                let reference = entity_map! { "scheme" => "fn".to_string() };
                match dyn_rt_jupyter_notebook_runtime::adapters::block_on::block_on(
                    executor.execute(&reference, None),
                ) {
                    Err(PathNotebookError::ExecutionFailed(msg)) if msg == "kaboom" => None,
                    other => Some(format!("got {other:?}")),
                }
            },
        },
    ];
    let mut report = TestReport::new(
        "reference_executor_port_cases",
        "ReferenceExecutor port contract via a mock (src/domain/client.rs)",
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
