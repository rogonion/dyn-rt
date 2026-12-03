//! `CollectSink`: records every emitted [`OutputEvent`] in order (tests,
//! debugging, post-hoc inspection).

use std::cell::RefCell;
use std::rc::Rc;

use crate::domain::ports::channel::{EventSink, OutputEvent};

pub type EventLog = Rc<RefCell<Vec<OutputEvent>>>;

/// An `EventSink` that appends every event to a shared log.
pub struct CollectSink {
    pub events: EventLog,
}

impl CollectSink {
    pub fn new() -> (Self, EventLog) {
        let events: EventLog = Rc::new(RefCell::new(Vec::new()));
        (
            CollectSink {
                events: events.clone(),
            },
            events,
        )
    }
}

impl EventSink for CollectSink {
    fn emit(&self, event: OutputEvent) {
        self.events.borrow_mut().push(event);
    }
}
