//! Cases for `src/adapters/sinks/collect.rs`: `CollectSink` records every
//! event in order; the closure blanket impl of `EventSink` works too.

use dyn_rt_notebook_runtime::adapters::sinks::collect::CollectSink;
use dyn_rt_notebook_runtime::domain::ports::channel::{EventSink, OutputEvent};
use dyn_rt_reflect::entity_map;
use dyn_rt_test_support::{TestReport, new_test_title};

struct Case {
    test_title: Option<String>,
    check: fn() -> Option<String>,
}

#[test]
fn collect_sink_cases() {
    let test_data: Vec<Case> = vec![
        Case {
            test_title: Some("CollectSink records every emitted event in order".to_string()),
            check: || {
                let (sink, log) = CollectSink::new();
                sink.emit(OutputEvent::Stream {
                    name: "stdout".to_string(),
                    text: "hi".to_string(),
                });
                sink.emit(OutputEvent::Result {
                    data: entity_map! { "value" => 1i64 },
                });
                let log = log.borrow();
                if log.len() != 2 {
                    return Some(format!("len = {}", log.len()));
                }
                match &log[0] {
                    OutputEvent::Stream { name, text } if name == "stdout" && text == "hi" => {}
                    other => return Some(format!("event0 = {other:?}")),
                }
                match &log[1] {
                    OutputEvent::Result { data } if data.get_i64("value") == Some(1) => {}
                    other => return Some(format!("event1 = {other:?}")),
                }
                None
            },
        },
        Case {
            test_title: Some("EventSink is blanket-implemented for closures".to_string()),
            check: || {
                let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                let seen2 = seen.clone();
                let sink: &dyn EventSink = &move |event: OutputEvent| {
                    seen2
                        .borrow_mut()
                        .push(format!("{:?}", std::mem::discriminant(&event)));
                };
                sink.emit(OutputEvent::Error {
                    ename: "E".to_string(),
                    evalue: "boom".to_string(),
                });
                if seen.borrow().len() != 1 {
                    return Some("closure sink did not fire".to_string());
                }
                None
            },
        },
    ];
    let mut report = TestReport::new(
        "collect_sink_cases",
        "CollectSink + closure EventSink (src/adapters/sinks/collect.rs, src/domain/ports/channel.rs)",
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
