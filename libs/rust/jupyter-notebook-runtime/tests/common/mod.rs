//! Helpers shared by the jupyter-notebook-runtime test suites (each suite file
//! is its own test crate, so this module is included per crate).
#![allow(dead_code, unused_macros, unused_imports)]

use std::cell::RefCell;
use std::rc::Rc;

use dyn_rt_jupyter_notebook_runtime::domain::kernel::MessageSink;
use dyn_rt_jupyter_notebook_runtime::domain::wire::JupyterMessage;

/// A collecting `MessageSink`: every emitted frame lands here, in order.
#[derive(Clone, Default)]
pub struct Collect {
    pub messages: Rc<RefCell<Vec<JupyterMessage>>>,
}

impl Collect {
    pub fn new() -> Self {
        Collect {
            messages: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub fn snapshot(&self) -> Vec<JupyterMessage> {
        self.messages.borrow().clone()
    }

    /// The `(channel, msg_type)` sequence of everything emitted so far.
    pub fn type_sequence(&self) -> Vec<(String, String)> {
        self.messages
            .borrow()
            .iter()
            .map(|m| (m.channel.as_str().to_string(), m.header.msg_type.clone()))
            .collect()
    }
}

impl MessageSink for Collect {
    fn emit(&self, msg: JupyterMessage) {
        self.messages.borrow_mut().push(msg);
    }
}
