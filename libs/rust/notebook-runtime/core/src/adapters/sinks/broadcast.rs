//! `BroadcastSink`: fans every emitted [`OutputEvent`] out to subscribed
//! listeners — the in-program channel. `subscribe` returns an unsubscribe
//! handle, like the wire channel's subscription model.

use std::cell::RefCell;
use std::rc::Rc;

use crate::domain::ports::channel::{EventSink, OutputEvent};

type Listener = Rc<dyn Fn(OutputEvent)>;

/// An `EventSink` that broadcasts each event to all current subscribers.
pub struct BroadcastSink {
    listeners: Rc<RefCell<Vec<Listener>>>,
}

impl BroadcastSink {
    pub fn new() -> Self {
        BroadcastSink {
            listeners: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Register a listener; returns the unsubscribe closure.
    pub fn subscribe(&self, listener: Listener) -> Rc<dyn Fn()> {
        let listeners = self.listeners.clone();
        self.listeners.borrow_mut().push(listener.clone());
        Rc::new(move || {
            listeners.borrow_mut().retain(|l| !Rc::ptr_eq(l, &listener));
        })
    }
}

impl Default for BroadcastSink {
    fn default() -> Self {
        Self::new()
    }
}

impl EventSink for BroadcastSink {
    fn emit(&self, event: OutputEvent) {
        for listener in self.listeners.borrow().iter() {
            listener(event.clone());
        }
    }
}
