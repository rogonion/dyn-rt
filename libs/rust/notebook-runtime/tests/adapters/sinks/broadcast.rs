//! Cases for `src/adapters/sinks/broadcast.rs`: `BroadcastSink` fans events out
//! to subscribers; the unsubscribe handle detaches.

use std::cell::RefCell;
use std::rc::Rc;

use dyn_rt_notebook_runtime::adapters::sinks::broadcast::BroadcastSink;
use dyn_rt_notebook_runtime::domain::ports::channel::{EventSink, OutputEvent};
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn broadcast_sink_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some("every subscriber receives each event (channel fan-out)".to_string()),
            check: || {
                let sink = BroadcastSink::new();
                let a = Rc::new(RefCell::new(Vec::new()));
                let b = Rc::new(RefCell::new(Vec::new()));
                let (a2, b2) = (a.clone(), b.clone());
                sink.subscribe(Rc::new(move |e| a2.borrow_mut().push(e)));
                sink.subscribe(Rc::new(move |e| b2.borrow_mut().push(e)));
                sink.emit(OutputEvent::Result {
                    data: entity_map! { "v" => 1i64 },
                });
                if a.borrow().len() != 1 || b.borrow().len() != 1 {
                    return Some("fan-out incomplete".to_string());
                }
                None
            },
        },
        Case {
            test_title: Some("the unsubscribe handle detaches the listener".to_string()),
            check: || {
                let sink = BroadcastSink::new();
                let a = Rc::new(RefCell::new(Vec::new()));
                let a2 = a.clone();
                let off = sink.subscribe(Rc::new(move |e| a2.borrow_mut().push(e)));
                sink.emit(OutputEvent::Stream {
                    name: "stdout".to_string(),
                    text: "one".to_string(),
                });
                off();
                sink.emit(OutputEvent::Stream {
                    name: "stdout".to_string(),
                    text: "two".to_string(),
                });
                if a.borrow().len() != 1 {
                    return Some(format!("after unsubscribe, len = {}", a.borrow().len()));
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "broadcast_sink_cases",
        "BroadcastSink subscribe/unsubscribe (src/adapters/sinks/broadcast.rs)",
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
